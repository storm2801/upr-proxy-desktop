use std::io;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::time::timeout;
use tracing::debug;

use crate::config::{Credentials, FALLBACK_HOST, is_upr_proxy_host};
use crate::wire::{read_head, split_host_port};

/// Tiempo máximo total para abrir y validar un túnel con el proxy de la UPR.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(12);
/// Tiempo máximo por candidato (DNS/conexión/handshake).
const ATTEMPT_TIMEOUT: Duration = Duration::from_secs(7);
/// Tiempo máximo para conectar el socket a un candidato del proxy.
const DIAL_TIMEOUT: Duration = Duration::from_secs(5);

/// Errores al hablar con el proxy de la UPR.
#[derive(Debug, thiserror::Error)]
pub enum UpstreamError {
    #[error("no se pudo conectar al proxy UPR en {host}:{port}: {source}")]
    Connect {
        host: String,
        port: u16,
        #[source]
        source: io::Error,
    },

    /// El upstream pidió autenticación. Credenciales incorrectas o ausentes.
    #[error("el proxy UPR rechazó las credenciales (407 Proxy Authentication Required)")]
    AuthRequired,

    #[error("el proxy UPR respondió {status} {reason}")]
    Status { status: u16, reason: String },

    #[error("el proxy UPR no respondió a tiempo ({0})")]
    Timeout(&'static str),

    #[error("respuesta inválida del proxy UPR: {0}")]
    Protocol(String),

    #[error("error de E/S con el proxy UPR: {0}")]
    Io(#[from] io::Error),
}

/// Cliente del proxy de la UPR.
///
/// Abre túneles explícitos con `CONNECT` y autenticación Basic. Nunca usa el
/// proxy del sistema: las conexiones son sockets directos. Esto evita el
/// bucle cuando el SO apunta a nuestro propio `127.0.0.1:8081`.
#[derive(Clone, Debug)]
pub struct UpstreamProxy {
    host: String,
    port: u16,
    /// IP de respaldo cuando el nombre del proxy no resuelve.
    fallback: Option<(String, u16)>,
    credentials: Option<Credentials>,
}

impl UpstreamProxy {
    pub fn new(host: impl Into<String>, port: u16, credentials: Option<Credentials>) -> Self {
        let host = host.into();
        // Los nombres de la UPR tienen respaldo por IP. Un host propio
        // (pruebas, proxy alternativo) se usa tal cual.
        let fallback = is_upr_proxy_host(&host).then(|| (FALLBACK_HOST.to_string(), port));

        Self {
            host,
            port,
            fallback,
            credentials,
        }
    }

    /// Fuerza un respaldo explícito para el host principal.
    pub fn with_fallback(mut self, host: impl Into<String>, port: u16) -> Self {
        self.fallback = Some((host.into(), port));
        self
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Cabecera `Proxy-Authorization` ya codificada, si hay credenciales.
    pub fn authorization_header(&self) -> Option<String> {
        self.credentials.as_ref().map(credentials_header)
    }

    /// Candidatos en orden. Para el proxy oficial de la UPR se prueba primero
    /// la IP de respaldo: en la red de la UPR suele ser más estable que DNS.
    fn candidates(&self) -> Vec<(String, u16)> {
        match &self.fallback {
            Some((host, port)) if host != &self.host || *port != self.port => {
                vec![(host.clone(), *port), (self.host.clone(), self.port)]
            }
            _ => vec![(self.host.clone(), self.port)],
        }
    }

    /// Abre un túnel hasta `target` (`host:puerto`) a través del proxy de la UPR.
    pub async fn connect(&self, target: &str) -> Result<TcpStream, UpstreamError> {
        Ok(self.connect_tunnel(target, HANDSHAKE_TIMEOUT).await?.0)
    }

    /// Igual que [`UpstreamProxy::connect`] con un tiempo límite propio.
    pub async fn connect_with_timeout(
        &self,
        target: &str,
        handshake_timeout: Duration,
    ) -> Result<TcpStream, UpstreamError> {
        Ok(self.connect_tunnel(target, handshake_timeout).await?.0)
    }

    /// Abre el túnel y devuelve también lo que el proxy haya entregado ya
    /// después de su respuesta `200`.
    ///
    /// Un upstream rápido puede mandar datos del destino pegados a la
    /// cabecera de respuesta. Descartarlos rompería la conexión, así que el
    /// llamador debe reenviarlos al cliente antes de empezar a copiar.
    pub async fn connect_tunnel(
        &self,
        target: &str,
        handshake_timeout: Duration,
    ) -> Result<(TcpStream, Vec<u8>), UpstreamError> {
        let mut first_error = None;

        for (host, port) in self.candidates() {
            let deadline = Instant::now() + handshake_timeout.min(ATTEMPT_TIMEOUT);
            match self.attempt(&host, port, target, deadline).await {
                Ok(tunnel) => return Ok(tunnel),
                Err(error) => {
                    // Un 407 no se arregla probando la IP de respaldo.
                    let fatal = matches!(error, UpstreamError::AuthRequired);
                    debug!(upstream = %host, %fatal, error = %error, "candidato upstream falló");
                    if first_error.is_none() {
                        first_error = Some(error);
                    }
                    if fatal {
                        break;
                    }
                }
            }
        }

        Err(first_error.unwrap_or(UpstreamError::Timeout("tiempo agotado")))
    }

    async fn attempt(
        &self,
        host: &str,
        port: u16,
        target: &str,
        deadline: Instant,
    ) -> Result<(TcpStream, Vec<u8>), UpstreamError> {
        let mut stream = self.dial(host, port, deadline).await?;
        let target = with_default_port(target);

        let mut request = format!(
            "CONNECT {target} HTTP/1.1\r\nHost: {target}\r\nProxy-Connection: keep-alive\r\n"
        );
        if let Some(auth) = self.authorization_header() {
            request.push_str("Proxy-Authorization: ");
            request.push_str(&auth);
            request.push_str("\r\n");
        }
        request.push_str("\r\n");

        debug!(target, upstream = host, "abriendo túnel CONNECT");

        timeout(remaining(deadline), stream.write_all(request.as_bytes()))
            .await
            .map_err(|_| UpstreamError::Timeout("enviando el CONNECT al proxy UPR"))??;

        let (head, rest) = timeout(remaining(deadline), read_head(&mut stream))
            .await
            .map_err(|_| UpstreamError::Timeout("leyendo la respuesta CONNECT del proxy UPR"))??;

        let status_line = first_line(&head);
        let (status, reason) = parse_status_line(&status_line)?;

        match status {
            200 => Ok((stream, rest)),
            407 => Err(UpstreamError::AuthRequired),
            other => Err(UpstreamError::Status {
                status: other,
                reason,
            }),
        }
    }

    /// Reenvía una petición HTTP plana (URI absoluta) al proxy de la UPR.
    ///
    /// No usa `CONNECT`: Squid suele rechazar túneles al puerto 80. La
    /// cabecera `Proxy-Authorization` se añade aquí. Devuelve el socket ya
    /// conectado y la cabecera de respuesta ya leída.
    pub async fn forward_plain(&self, head: &[u8]) -> Result<(TcpStream, Vec<u8>), UpstreamError> {
        self.forward_plain_with_timeout(head, HANDSHAKE_TIMEOUT)
            .await
    }

    /// Igual que [`UpstreamProxy::forward_plain`] con un tiempo límite propio.
    pub async fn forward_plain_with_timeout(
        &self,
        head: &[u8],
        handshake_timeout: Duration,
    ) -> Result<(TcpStream, Vec<u8>), UpstreamError> {
        let authorization = self.authorization_header();
        let request = inject_proxy_authorization(head, authorization.as_deref());
        let mut first_error = None;

        for (host, port) in self.candidates() {
            let deadline = Instant::now() + handshake_timeout.min(ATTEMPT_TIMEOUT);
            match self.forward_attempt(&host, port, &request, deadline).await {
                Ok(result) => return Ok(result),
                Err(error) => {
                    let fatal = matches!(error, UpstreamError::AuthRequired);
                    debug!(upstream = %host, %fatal, error = %error, "candidato upstream falló");
                    if first_error.is_none() {
                        first_error = Some(error);
                    }
                    if fatal {
                        break;
                    }
                }
            }
        }

        Err(first_error.unwrap_or(UpstreamError::Timeout("tiempo agotado")))
    }

    async fn forward_attempt(
        &self,
        host: &str,
        port: u16,
        request: &[u8],
        deadline: Instant,
    ) -> Result<(TcpStream, Vec<u8>), UpstreamError> {
        let mut stream = self.dial(host, port, deadline).await?;

        timeout(remaining(deadline), stream.write_all(request))
            .await
            .map_err(|_| UpstreamError::Timeout("enviando la petición al proxy UPR"))??;

        let (head, rest) = timeout(remaining(deadline), read_head(&mut stream))
            .await
            .map_err(|_| UpstreamError::Timeout("leyendo la respuesta del proxy UPR"))??;

        let (status, _reason) = parse_status_line(&first_line(&head))?;
        if status == 407 {
            return Err(UpstreamError::AuthRequired);
        }

        let mut response = head;
        response.extend_from_slice(&rest);
        Ok((stream, response))
    }

    async fn dial(
        &self,
        host: &str,
        port: u16,
        deadline: Instant,
    ) -> Result<TcpStream, UpstreamError> {
        timeout(
            remaining(deadline).min(DIAL_TIMEOUT),
            TcpStream::connect((host, port)),
        )
        .await
        .map_err(|_| UpstreamError::Timeout("conectando al proxy UPR"))?
        .map_err(|source| UpstreamError::Connect {
            host: host.to_string(),
            port,
            source,
        })
    }
}

fn remaining(deadline: Instant) -> Duration {
    deadline.saturating_duration_since(Instant::now())
}

/// Añade `:443` cuando el destino de un `CONNECT` no trae puerto.
fn with_default_port(target: &str) -> String {
    if split_host_port(target).is_some() {
        target.to_string()
    } else {
        format!("{target}:443")
    }
}

/// Añade la autenticación del proxy a una petición HTTP plana.
///
/// Trabaja byte a byte: la cabecera puede venir con finales de línea `LF` o
/// mezclar valores que no son UTF-8, y se copia sin tocarlos. Sustituye
/// cualquier `Proxy-Authorization` que mande el cliente y quita
/// `Proxy-Connection`, que solo tiene sentido hacia el proxy local.
pub fn inject_proxy_authorization(head: &[u8], authorization: Option<&str>) -> Vec<u8> {
    let mut out = Vec::with_capacity(head.len() + 128);
    let mut first = true;

    for line in head.split_inclusive(|byte| *byte == b'\n') {
        if first {
            first = false;
            out.extend_from_slice(line);
            continue;
        }

        let body = line.strip_suffix(b"\n").unwrap_or(line);
        let body = body.strip_suffix(b"\r").unwrap_or(body);

        if body.is_empty() {
            continue;
        }

        if let Some(colon) = body.iter().position(|byte| *byte == b':') {
            let name = body[..colon].trim_ascii();
            if name.eq_ignore_ascii_case(b"proxy-authorization")
                || name.eq_ignore_ascii_case(b"proxy-connection")
            {
                continue;
            }
        }

        out.extend_from_slice(line);
    }

    if let Some(auth) = authorization {
        out.extend_from_slice(b"Proxy-Authorization: ");
        out.extend_from_slice(auth.as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b"\r\n");
    out
}

fn credentials_header(credentials: &Credentials) -> String {
    let raw = format!("{}:{}", credentials.username, credentials.password);
    format!("Basic {}", BASE64.encode(raw))
}

fn first_line(head: &[u8]) -> String {
    let line_end = head.iter().position(|b| *b == b'\n').unwrap_or(head.len());
    String::from_utf8_lossy(&head[..line_end])
        .trim()
        .to_string()
}

fn parse_status_line(line: &str) -> Result<(u16, String), UpstreamError> {
    let mut parts = line.split_whitespace();
    let version = parts.next().unwrap_or_default();

    if !version.starts_with("HTTP/") {
        return Err(UpstreamError::Protocol(format!(
            "línea de estado inválida: {line:?}"
        )));
    }

    let status = parts
        .next()
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| UpstreamError::Protocol(format!("código de estado inválido: {line:?}")))?;

    let reason = parts.collect::<Vec<_>>().join(" ");
    Ok((status, reason))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::DEFAULT_UPSTREAM_HOST;

    #[test]
    fn encodes_basic_credentials() {
        let creds = Credentials::new("alumno", "s3cr3t");
        let proxy = UpstreamProxy::new("proxy.upr.edu.cu", 8080, Some(creds));

        // base64("alumno:s3cr3t")
        assert_eq!(
            proxy.authorization_header().as_deref(),
            Some("Basic YWx1bW5vOnMzY3IzdA==")
        );
    }

    #[test]
    fn no_credentials_means_no_header() {
        let proxy = UpstreamProxy::new("proxy.upr.edu.cu", 8080, None);
        assert_eq!(proxy.authorization_header(), None);
    }

    #[test]
    fn official_host_gets_ip_fallback() {
        let proxy = UpstreamProxy::new(DEFAULT_UPSTREAM_HOST, 8080, None);
        let candidates = proxy.candidates();

        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0].0, FALLBACK_HOST);
        assert_eq!(candidates[0].1, 8080);
        assert_eq!(candidates[1].0, DEFAULT_UPSTREAM_HOST);
    }

    #[test]
    fn alias_host_gets_ip_fallback() {
        let proxy = UpstreamProxy::new("upstream-proxy.upr.edu.cu", 8080, None);
        let candidates = proxy.candidates();

        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0].0, FALLBACK_HOST);
        assert_eq!(candidates[1].0, "upstream-proxy.upr.edu.cu");
    }

    #[test]
    fn custom_host_has_no_fallback() {
        let proxy = UpstreamProxy::new("127.0.0.1", 18080, None);
        assert_eq!(proxy.candidates().len(), 1);
    }

    #[test]
    fn parses_status_lines() {
        assert_eq!(
            parse_status_line("HTTP/1.1 200 Connection Established").unwrap(),
            (200, "Connection Established".to_string())
        );
        assert!(matches!(
            parse_status_line("HTTP/1.0 407 Proxy Authentication Required").unwrap(),
            (407, _)
        ));
        assert!(parse_status_line("basura").is_err());
    }

    #[test]
    fn credentials_debug_hides_password() {
        let creds = Credentials::new("alumno", "s3cr3t");
        let rendered = format!("{creds:?}");

        assert!(!rendered.contains("s3cr3t"));
        assert!(rendered.contains("alumno"));
    }

    #[test]
    fn plain_request_gets_proxy_authorization() {
        let head = b"GET http://example.com/ HTTP/1.1\r\nHost: example.com\r\nProxy-Authorization: Basic viejo\r\nProxy-Connection: keep-alive\r\n\r\n";
        let rewritten = inject_proxy_authorization(head, Some("Basic nuevo"));
        let text = String::from_utf8(rewritten).unwrap();

        assert!(text.starts_with("GET http://example.com/ HTTP/1.1\r\n"));
        assert!(text.contains("Proxy-Authorization: Basic nuevo\r\n"));
        assert!(!text.contains("Basic viejo"));
        assert!(!text.contains("Proxy-Connection"));
        assert!(text.ends_with("\r\n\r\n"));
    }

    #[test]
    fn plain_request_without_credentials_has_no_auth_header() {
        let head = b"GET http://example.com/ HTTP/1.1\r\nHost: example.com\r\n\r\n";
        let text = String::from_utf8(inject_proxy_authorization(head, None)).unwrap();

        assert!(!text.to_lowercase().contains("proxy-authorization"));
    }

    #[test]
    fn inject_keeps_bytes_and_line_endings() {
        // Un valor con bytes que no son UTF-8 válido debe llegar intacto.
        let head = b"GET http://example.com/ HTTP/1.1\nX-Dato: \xFF\xFE\n\n";
        let rewritten = inject_proxy_authorization(head, Some("Basic x"));

        assert!(rewritten.starts_with(b"GET http://example.com/ HTTP/1.1\n"));
        assert!(rewritten.windows(10).any(|w| w == b"X-Dato: \xFF\xFE"));
        assert!(rewritten.ends_with(b"Proxy-Authorization: Basic x\r\n\r\n"));
    }

    #[test]
    fn connect_target_gets_default_port() {
        assert_eq!(with_default_port("example.com"), "example.com:443");
        assert_eq!(with_default_port("example.com:8443"), "example.com:8443");
        assert_eq!(with_default_port("[::1]"), "[::1]:443");
        assert_eq!(with_default_port("[::1]:443"), "[::1]:443");
    }
}

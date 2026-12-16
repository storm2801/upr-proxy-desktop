use std::io;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::time::timeout;
use tracing::debug;

use crate::config::Credentials;
use crate::wire::read_head;

/// Tiempo máximo para abrir y validar un túnel con el proxy de la UPR.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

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
    credentials: Option<Credentials>,
}

impl UpstreamProxy {
    pub fn new(host: impl Into<String>, port: u16, credentials: Option<Credentials>) -> Self {
        Self {
            host: host.into(),
            port,
            credentials,
        }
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

    /// Abre un túnel hasta `target` (`host:puerto`) a través del proxy de la UPR.
    pub async fn connect(&self, target: &str) -> Result<TcpStream, UpstreamError> {
        self.connect_with_timeout(target, HANDSHAKE_TIMEOUT).await
    }

    /// Igual que [`UpstreamProxy::connect`] con un tiempo límite propio.
    pub async fn connect_with_timeout(
        &self,
        target: &str,
        handshake_timeout: Duration,
    ) -> Result<TcpStream, UpstreamError> {
        let mut stream = timeout(
            handshake_timeout,
            TcpStream::connect((self.host.as_str(), self.port)),
        )
        .await
        .map_err(|_| UpstreamError::Timeout("conectando al proxy UPR"))?
        .map_err(|source| UpstreamError::Connect {
            host: self.host.clone(),
            port: self.port,
            source,
        })?;

        let mut request = format!(
            "CONNECT {target} HTTP/1.1\r\nHost: {target}\r\nProxy-Connection: keep-alive\r\n"
        );
        if let Some(auth) = self.authorization_header() {
            request.push_str("Proxy-Authorization: ");
            request.push_str(&auth);
            request.push_str("\r\n");
        }
        request.push_str("\r\n");

        debug!(target, upstream = %self.host, "abriendo túnel CONNECT");

        timeout(handshake_timeout, stream.write_all(request.as_bytes()))
            .await
            .map_err(|_| UpstreamError::Timeout("enviando el CONNECT al proxy UPR"))??;

        let (head, _rest) = timeout(handshake_timeout, read_head(&mut stream))
            .await
            .map_err(|_| UpstreamError::Timeout("leyendo la respuesta CONNECT del proxy UPR"))??;

        let status_line = first_line(&head);
        let (status, reason) = parse_status_line(&status_line)?;

        match status {
            200 => Ok(stream),
            407 => Err(UpstreamError::AuthRequired),
            other => Err(UpstreamError::Status {
                status: other,
                reason,
            }),
        }
    }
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
}

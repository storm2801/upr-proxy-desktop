use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tracing::{debug, info, warn};

use crate::config::Config;
use crate::upstream::{UpstreamError, UpstreamProxy};
use crate::wire::read_head;

const SOCKS5_VERSION: u8 = 0x05;
const SOCKS5_CMD_CONNECT: u8 = 0x01;

/// Errores al arrancar el proxy local.
#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    #[error("no se pudo escuchar en {addr}: {source}")]
    Bind {
        addr: SocketAddr,
        #[source]
        source: io::Error,
    },
}

/// Contadores del proxy, útiles para la interfaz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ProxyStats {
    /// Conexiones aceptadas desde que arrancó el proxy.
    pub connections: u64,
    /// Conexiones abiertas ahora mismo.
    pub active: u64,
    /// Bytes enviados del cliente al proxy de la UPR.
    pub bytes_up: u64,
    /// Bytes recibidos del proxy de la UPR hacia el cliente.
    pub bytes_down: u64,
    /// Tiempo desde que arrancó el proxy.
    pub uptime: Duration,
}

#[derive(Debug, Default)]
struct StatsInner {
    connections: AtomicU64,
    active: AtomicU64,
    bytes_up: AtomicU64,
    bytes_down: AtomicU64,
}

struct ActiveGuard<'a>(&'a StatsInner);

impl Drop for ActiveGuard<'_> {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Proxy local de UPR Proxy Desktop.
///
/// Acepta HTTP `CONNECT` y SOCKS5 en el mismo puerto y encadena cada
/// conexión al proxy de la UPR.
pub struct ProxyServer {
    config: Config,
}

/// Proxy local ya escuchando.
pub struct RunningServer {
    local_addr: SocketAddr,
    stats: Arc<StatsInner>,
    started: Instant,
    shutdown_tx: Option<oneshot::Sender<()>>,
    join: Option<JoinHandle<()>>,
}

impl ProxyServer {
    pub fn new(config: Config) -> Self {
        Self { config }
    }

    /// Empieza a escuchar. Con `listen` en puerto `0` el SO elige uno libre.
    pub async fn start(self) -> Result<RunningServer, ServerError> {
        let listener = TcpListener::bind(self.config.listen)
            .await
            .map_err(|source| ServerError::Bind {
                addr: self.config.listen,
                source,
            })?;

        let local_addr = listener.local_addr().map_err(|source| ServerError::Bind {
            addr: self.config.listen,
            source,
        })?;

        let upstream = Arc::new(UpstreamProxy::new(
            self.config.upstream_host.clone(),
            self.config.upstream_port,
            self.config.credentials.clone(),
        ));

        let stats = Arc::new(StatsInner::default());
        let task_stats = Arc::clone(&stats);
        let (shutdown_tx, mut shutdown_rx) = oneshot::channel();

        let join = tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut shutdown_rx => {
                        debug!("señal de apagado recibida");
                        break;
                    }
                    accepted = listener.accept() => {
                        match accepted {
                            Ok((stream, peer)) => {
                                let upstream = Arc::clone(&upstream);
                                let stats = Arc::clone(&task_stats);
                                tokio::spawn(async move {
                                    handle_connection(stream, peer, local_addr, upstream, stats).await;
                                });
                            }
                            Err(error) => warn!(%error, "falló accept()"),
                        }
                    }
                }
            }
            info!("proxy local detenido");
        });

        info!(%local_addr, "proxy local escuchando");

        Ok(RunningServer {
            local_addr,
            stats,
            started: Instant::now(),
            shutdown_tx: Some(shutdown_tx),
            join: Some(join),
        })
    }
}

impl RunningServer {
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Copia actual de los contadores.
    pub fn stats(&self) -> ProxyStats {
        ProxyStats {
            connections: self.stats.connections.load(Ordering::Relaxed),
            active: self.stats.active.load(Ordering::Relaxed),
            bytes_up: self.stats.bytes_up.load(Ordering::Relaxed),
            bytes_down: self.stats.bytes_down.load(Ordering::Relaxed),
            uptime: self.started.elapsed(),
        }
    }

    /// Detiene el proxy y espera a que el bucle termine.
    pub async fn shutdown(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(join) = self.join.take() {
            let _ = join.await;
        }
    }
}

impl Drop for RunningServer {
    fn drop(&mut self) {
        if let Some(join) = self.join.take() {
            join.abort();
        }
    }
}

#[derive(Debug, thiserror::Error)]
enum HandlerError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("{0}")]
    Protocol(String),
}

async fn handle_connection(
    stream: TcpStream,
    peer: SocketAddr,
    local_addr: SocketAddr,
    upstream: Arc<UpstreamProxy>,
    stats: Arc<StatsInner>,
) {
    let mut first = [0u8; 1];
    match stream.peek(&mut first).await {
        Ok(0) | Err(_) => return,
        Ok(_) => {}
    }

    stats.connections.fetch_add(1, Ordering::Relaxed);
    stats.active.fetch_add(1, Ordering::Relaxed);
    let _active = ActiveGuard(&stats);

    let result = if first[0] == SOCKS5_VERSION {
        handle_socks5(stream, &upstream, &stats).await
    } else {
        handle_http(stream, local_addr, &upstream, &stats).await
    };

    if let Err(error) = result {
        debug!(%peer, %error, "conexión cerrada");
    }
}

async fn handle_http(
    mut client: TcpStream,
    local_addr: SocketAddr,
    upstream: &UpstreamProxy,
    stats: &StatsInner,
) -> Result<(), HandlerError> {
    let (head, leftover) = read_head(&mut client).await?;
    let request_line = first_line(&head);

    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| {
            HandlerError::Protocol(format!("línea de petición inválida: {request_line:?}"))
        })?
        .to_string();
    let target = parts
        .next()
        .ok_or_else(|| HandlerError::Protocol(format!("petición sin destino: {request_line:?}")))?
        .to_string();

    // En HTTP plano el destino llega como URI absoluta.
    let loop_target = authority_of_uri(&target).unwrap_or_else(|| target.clone());
    if is_same_endpoint(&loop_target, local_addr) {
        write_http_error(
            &mut client,
            400,
            "Bad Request",
            "proxy-loop",
            "El destino es este mismo proxy local. Revisa la configuración para no crear un bucle.",
        )
        .await?;
        return Ok(());
    }

    if method.eq_ignore_ascii_case("CONNECT") {
        forward_connect(client, &target, leftover, upstream, stats).await
    } else {
        forward_plain_http(client, &target, head, leftover, upstream, stats).await
    }
}

async fn forward_connect(
    mut client: TcpStream,
    target: &str,
    leftover: Vec<u8>,
    upstream: &UpstreamProxy,
    stats: &StatsInner,
) -> Result<(), HandlerError> {
    if is_ip_literal(target) {
        // Squid de la UPR rechaza destinos con IP literal sobre CONNECT.
        warn!(
            target,
            "destino con IP literal; el proxy UPR puede rechazarlo"
        );
    }

    match upstream.connect(target).await {
        Ok(mut server) => {
            client
                .write_all(
                    b"HTTP/1.1 200 Connection Established\r\nProxy-Agent: upr-proxy-desktop\r\n\r\n",
                )
                .await?;

            if !leftover.is_empty() {
                server.write_all(&leftover).await?;
                stats
                    .bytes_up
                    .fetch_add(leftover.len() as u64, Ordering::Relaxed);
            }

            relay(client, server, stats).await?;
        }
        Err(error) => {
            warn!(target, %error, "no se pudo abrir el túnel");
            respond_upstream_error(&mut client, &error).await?;
        }
    }

    Ok(())
}

async fn forward_plain_http(
    mut client: TcpStream,
    target: &str,
    head: Vec<u8>,
    leftover: Vec<u8>,
    upstream: &UpstreamProxy,
    stats: &StatsInner,
) -> Result<(), HandlerError> {
    let authority = match authority_of_uri(target) {
        Some(authority) => authority,
        None => {
            write_http_error(
                &mut client,
                400,
                "Bad Request",
                "absolute-uri-required",
                "Un proxy HTTP necesita una URI absoluta, por ejemplo GET http://ejemplo.com/ HTTP/1.1.",
            )
            .await?;
            return Ok(());
        }
    };

    // El proxy de la UPR exige sus credenciales también en HTTP plano. La
    // petición viaja directa al proxy, no dentro de un túnel CONNECT.
    match upstream.forward_plain(&head).await {
        Ok((mut server, response)) => {
            debug!(%authority, "petición HTTP reenviada");
            client.write_all(&response).await?;
            stats
                .bytes_down
                .fetch_add(response.len() as u64, Ordering::Relaxed);
            stats
                .bytes_up
                .fetch_add(head.len() as u64, Ordering::Relaxed);

            if !leftover.is_empty() {
                server.write_all(&leftover).await?;
                stats
                    .bytes_up
                    .fetch_add(leftover.len() as u64, Ordering::Relaxed);
            }

            relay(client, server, stats).await?;
        }
        Err(error) => {
            warn!(target, %error, "no se pudo reenviar la petición");
            respond_upstream_error(&mut client, &error).await?;
        }
    }

    Ok(())
}

async fn handle_socks5(
    mut client: TcpStream,
    upstream: &UpstreamProxy,
    stats: &StatsInner,
) -> Result<(), HandlerError> {
    let mut greeting = [0u8; 2];
    client.read_exact(&mut greeting).await?;

    if greeting[0] != SOCKS5_VERSION {
        return Err(HandlerError::Protocol(format!(
            "versión SOCKS inválida: {}",
            greeting[0]
        )));
    }

    let mut methods = vec![0u8; greeting[1] as usize];
    client.read_exact(&mut methods).await?;

    // Sin autenticación local: el proxy solo escucha en 127.0.0.1.
    client.write_all(&[SOCKS5_VERSION, 0x00]).await?;

    let mut request = [0u8; 4];
    client.read_exact(&mut request).await?;

    let command = request[1];
    let address_type = request[3];

    if command != SOCKS5_CMD_CONNECT {
        write_socks5_reply(&mut client, 0x07).await?; // comando no soportado
        return Ok(());
    }

    let host = match address_type {
        0x01 => {
            let mut octets = [0u8; 4];
            client.read_exact(&mut octets).await?;
            std::net::Ipv4Addr::from(octets).to_string()
        }
        0x03 => {
            let length = client.read_u8().await? as usize;
            let mut name = vec![0u8; length];
            client.read_exact(&mut name).await?;
            String::from_utf8(name)
                .map_err(|_| HandlerError::Protocol("nombre SOCKS5 inválido".to_string()))?
        }
        0x04 => {
            let mut octets = [0u8; 16];
            client.read_exact(&mut octets).await?;
            std::net::Ipv6Addr::from(octets).to_string()
        }
        other => {
            write_socks5_reply(&mut client, 0x08).await?; // tipo de dirección no soportado
            return Err(HandlerError::Protocol(format!(
                "tipo de dirección SOCKS5 desconocido: {other}"
            )));
        }
    };

    let port = client.read_u16().await?;
    let target = format!("{host}:{port}");

    match upstream.connect(&target).await {
        Ok(server) => {
            write_socks5_reply(&mut client, 0x00).await?;
            relay(client, server, stats).await?;
        }
        Err(error) => {
            warn!(target, %error, "SOCKS5 no pudo abrir el túnel");
            let reply = match error {
                UpstreamError::AuthRequired => 0x02, // no permitido
                _ => 0x05,                           // conexión rechazada
            };
            write_socks5_reply(&mut client, reply).await?;
        }
    }

    Ok(())
}

/// Copia datos en ambas direcciones y cuenta los bytes.
async fn relay(client: TcpStream, server: TcpStream, stats: &StatsInner) -> io::Result<()> {
    let (mut client_read, mut client_write) = tokio::io::split(client);
    let (mut server_read, mut server_write) = tokio::io::split(server);

    let up = async {
        let moved = tokio::io::copy(&mut client_read, &mut server_write).await?;
        stats.bytes_up.fetch_add(moved, Ordering::Relaxed);
        server_write.shutdown().await
    };

    let down = async {
        let moved = tokio::io::copy(&mut server_read, &mut client_write).await?;
        stats.bytes_down.fetch_add(moved, Ordering::Relaxed);
        client_write.shutdown().await
    };

    let (up, down) = tokio::join!(up, down);
    up?;
    down?;
    Ok(())
}

async fn write_socks5_reply(client: &mut TcpStream, reply: u8) -> io::Result<()> {
    // Éxito o error con dirección de enlace 0.0.0.0:0.
    client
        .write_all(&[SOCKS5_VERSION, reply, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
        .await
}

async fn respond_upstream_error(client: &mut TcpStream, error: &UpstreamError) -> io::Result<()> {
    match error {
        UpstreamError::AuthRequired => {
            write_http_error(
                client,
                502,
                "Bad Gateway",
                "upstream-auth",
                "El proxy UPR rechazó las credenciales (407). Revisa usuario y contraseña.",
            )
            .await
        }
        other => {
            write_http_error(
                client,
                502,
                "Bad Gateway",
                "upstream-error",
                &other.to_string(),
            )
            .await
        }
    }
}

async fn write_http_error(
    client: &mut TcpStream,
    status: u16,
    reason: &str,
    tag: &str,
    message: &str,
) -> io::Result<()> {
    let body = format!("{message}\n");
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         X-Upr-Proxy-Error: {tag}\r\n\
         Connection: close\r\n\
         \r\n\
         {body}",
        body.len()
    );

    client.write_all(response.as_bytes()).await?;
    client.shutdown().await
}

fn first_line(head: &[u8]) -> String {
    let line_end = head
        .iter()
        .position(|b| *b == b'\r' || *b == b'\n')
        .unwrap_or(head.len());
    String::from_utf8_lossy(&head[..line_end])
        .trim()
        .to_string()
}

/// `http://ejemplo.com/ruta` -> `ejemplo.com:80`.
fn authority_of_uri(uri: &str) -> Option<String> {
    let (scheme, rest) = uri.split_once("://")?;
    let authority = rest
        .split(['/', '?', '#'])
        .next()
        .filter(|authority| !authority.is_empty())?;

    if authority.contains(':') {
        Some(authority.to_string())
    } else {
        let port = match scheme.to_ascii_lowercase().as_str() {
            "https" => 443,
            _ => 80,
        };
        Some(format!("{authority}:{port}"))
    }
}

fn is_same_endpoint(target: &str, local_addr: SocketAddr) -> bool {
    target == local_addr.to_string()
        || target == format!("localhost:{}", local_addr.port())
        || target == format!("127.0.0.1:{}", local_addr.port())
}

/// Detección simple de IP literal en `host:puerto` (IPv4 o IPv6 entre corchetes).
fn is_ip_literal(target: &str) -> bool {
    let host = if let Some(rest) = target.strip_prefix('[') {
        rest.split(']').next().unwrap_or_default()
    } else {
        target.rsplit_once(':').map_or(target, |(host, _)| host)
    };

    host.parse::<std::net::IpAddr>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_authority_from_absolute_uri() {
        assert_eq!(
            authority_of_uri("http://ejemplo.com/ruta?a=1").as_deref(),
            Some("ejemplo.com:80")
        );
        assert_eq!(
            authority_of_uri("https://ejemplo.com").as_deref(),
            Some("ejemplo.com:443")
        );
        assert_eq!(
            authority_of_uri("http://ejemplo.com:8080/").as_deref(),
            Some("ejemplo.com:8080")
        );
        assert_eq!(authority_of_uri("/solo/ruta"), None);
    }

    #[test]
    fn detects_ip_literals() {
        assert!(is_ip_literal("10.2.1.80:8080"));
        assert!(is_ip_literal("[::1]:443"));
        assert!(!is_ip_literal("proxy.upr.edu.cu:8080"));
    }

    #[test]
    fn detects_self_target() {
        let local = "127.0.0.1:8081".parse().unwrap();
        assert!(is_same_endpoint("127.0.0.1:8081", local));
        assert!(is_same_endpoint("localhost:8081", local));
        assert!(!is_same_endpoint("proxy.upr.edu.cu:8080", local));
    }

    #[test]
    fn detects_self_target_in_absolute_uri() {
        let local = "127.0.0.1:8081".parse().unwrap();
        let target = authority_of_uri("http://127.0.0.1:8081/x").unwrap();
        assert!(is_same_endpoint(&target, local));
    }

    #[test]
    fn reads_request_line() {
        assert_eq!(
            first_line(b"CONNECT example.com:443 HTTP/1.1\r\nHost: x\r\n\r\n"),
            "CONNECT example.com:443 HTTP/1.1"
        );
    }
}

use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, oneshot};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::timeout;
use tracing::{debug, info, warn};

#[cfg(target_os = "linux")]
use socket2::{Domain, Protocol, Socket, Type};

use crate::config::Config;
use crate::telegram::proxy_targets;
use crate::upstream::{UpstreamError, UpstreamProxy};
use crate::wire::{read_head, split_host_port};

#[cfg(target_os = "linux")]
use crate::wire::{InitialRecord, read_initial_record, tls_sni};

const SOCKS5_VERSION: u8 = 0x05;
const SOCKS5_CMD_CONNECT: u8 = 0x01;
/// Tiempo máximo para que el cliente complete el saludo inicial.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(20);
/// Tiempo máximo por destino `CONNECT` del tráfico MTProto.
const TELEGRAM_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Una conexión sin tráfico en ninguna dirección se cierra.
const IDLE_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// Tope de conexiones simultáneas: evita que un proceso local agote recursos.
const MAX_CONNECTIONS: usize = 256;
/// Pausa tras un `accept()` fallido para no girar en vacío.
const ACCEPT_BACKOFF: Duration = Duration::from_millis(50);
const RELAY_BUFFER: usize = 16 * 1024;

/// Errores al arrancar el proxy local.
#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    #[error("no se pudo escuchar en {addr}: {source}")]
    Bind {
        addr: SocketAddr,
        #[source]
        source: io::Error,
    },
    #[error("no se pudo escuchar la captura transparente en el puerto {port}: {source}")]
    TransparentBind {
        port: u16,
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
    transparent_tls: bool,
}

/// Proxy local ya escuchando.
pub struct RunningServer {
    local_addr: SocketAddr,
    stats: Arc<StatsInner>,
    started: Instant,
    shutdowns: Vec<oneshot::Sender<()>>,
    joins: Vec<JoinHandle<()>>,
}

impl ProxyServer {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            transparent_tls: false,
        }
    }

    /// Activa el segundo oyente de la captura transparente de Linux.
    ///
    /// En el puerto `18443` atiende TLS:443, HTTP:80 y el tráfico que
    /// `iptables`/`ip6tables` redirijan allí.
    pub fn with_transparent_tls(mut self, enabled: bool) -> Self {
        self.transparent_tls = enabled && cfg!(target_os = "linux");
        self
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
        let limiter = Arc::new(Semaphore::new(MAX_CONNECTIONS));
        let mut shutdowns = Vec::new();
        let mut joins = Vec::new();

        #[cfg(target_os = "linux")]
        let tls_listener = if self.transparent_tls {
            let port = crate::transparent::TLS_PORT;
            Some(
                bind_transparent_tls()
                    .map_err(|source| ServerError::TransparentBind { port, source })?,
            )
        } else {
            None
        };

        let (shutdown_tx, shutdown_rx) = oneshot::channel();
        let join = tokio::spawn(accept_loop(
            listener,
            ListenerMode::Proxy,
            shutdown_rx,
            Arc::clone(&upstream),
            Arc::clone(&stats),
            Arc::clone(&limiter),
            local_addr,
        ));
        shutdowns.push(shutdown_tx);
        joins.push(join);

        #[cfg(target_os = "linux")]
        if let Some(tls_listener) = tls_listener {
            let (shutdown_tx, shutdown_rx) = oneshot::channel();
            let join = tokio::spawn(accept_loop(
                tls_listener,
                ListenerMode::TransparentTls,
                shutdown_rx,
                upstream,
                stats.clone(),
                limiter,
                local_addr,
            ));
            shutdowns.push(shutdown_tx);
            joins.push(join);
            info!(
                port = crate::transparent::TLS_PORT,
                "captura transparente TLS escuchando"
            );
        }

        info!(%local_addr, "proxy local escuchando");

        Ok(RunningServer {
            local_addr,
            stats,
            started: Instant::now(),
            shutdowns,
            joins,
        })
    }
}

#[cfg(target_os = "linux")]
fn bind_transparent_tls() -> io::Result<TcpListener> {
    // Una sola ventana atiende las redirecciones de iptables e ip6tables.
    let socket = Socket::new(Domain::IPV6, Type::STREAM, Some(Protocol::TCP))?;
    socket.set_reuse_address(true)?;
    socket.set_only_v6(false)?;
    let addr = SocketAddr::from((
        std::net::Ipv6Addr::UNSPECIFIED,
        crate::transparent::TLS_PORT,
    ));
    socket.bind(&addr.into())?;
    socket.listen(1024)?;
    let listener: std::net::TcpListener = socket.into();
    listener.set_nonblocking(true)?;
    TcpListener::from_std(listener)
}

/// Dirección real sustituida por `REDIRECT` en una conexión ya aceptada.
#[cfg(target_os = "linux")]
fn original_dst(stream: &TcpStream) -> io::Result<SocketAddr> {
    use std::os::fd::AsRawFd;

    const SO_ORIGINAL_DST: libc::c_int = 80;

    // SAFETY: `getsockopt` rellena estructuras locales del tamaño correcto
    // y no conserva los punteros después de la llamada.
    #[allow(unsafe_code)]
    unsafe {
        let mut v4: libc::sockaddr_in = std::mem::zeroed();
        let mut len = std::mem::size_of_val(&v4) as libc::socklen_t;
        let ok = libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_IP,
            SO_ORIGINAL_DST,
            &mut v4 as *mut _ as *mut libc::c_void,
            &mut len,
        );
        if ok == 0 && len as usize >= std::mem::size_of_val(&v4) {
            let ip = std::net::Ipv4Addr::from(u32::from_be(v4.sin_addr.s_addr));
            return Ok(SocketAddr::new(IpAddr::V4(ip), u16::from_be(v4.sin_port)));
        }

        let mut v6: libc::sockaddr_in6 = std::mem::zeroed();
        let mut len = std::mem::size_of_val(&v6) as libc::socklen_t;
        let ok = libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_IPV6,
            SO_ORIGINAL_DST,
            &mut v6 as *mut _ as *mut libc::c_void,
            &mut len,
        );
        if ok == 0 && len as usize >= std::mem::size_of_val(&v6) {
            let ip = std::net::Ipv6Addr::from(v6.sin6_addr.s6_addr);
            return Ok(SocketAddr::new(IpAddr::V6(ip), u16::from_be(v6.sin6_port)));
        }
    }

    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "no se pudo leer el destino original de la redirección",
    ))
}

/// Abre un túnel MTProto probando la IP literal antes que el alias del DC.
async fn connect_telegram_tunnel(
    targets: [String; 2],
    upstream: &UpstreamProxy,
    handshake_timeout: Duration,
) -> Result<(TcpStream, Vec<u8>, String), UpstreamError> {
    let mut last_error = None;

    for target in targets {
        debug!(%target, "abriendo túnel MTProto");
        match upstream.connect_tunnel(&target, handshake_timeout).await {
            Ok((stream, greeting)) => return Ok((stream, greeting, target)),
            Err(error) => {
                debug!(%target, %error, "destino MTProto falló");
                last_error = Some(error);
            }
        }
    }

    Err(last_error.unwrap_or(UpstreamError::Timeout("sin destinos MTProto")))
}

/// Abre el túnel de un `CONNECT` HTTP o SOCKS5. Si el destino es una IP
/// conocida de Telegram, prueba primero la IP literal y luego el alias del
/// centro de datos, porque el proxy de la UPR suele rechazar la IP.
async fn connect_tunnel_with_telegram_fallback(
    target: &str,
    upstream: &UpstreamProxy,
    handshake_timeout: Duration,
) -> Result<(TcpStream, Vec<u8>, String), UpstreamError> {
    if let Some(targets) = telegram_targets(target) {
        let timeout = TELEGRAM_CONNECT_TIMEOUT.min(handshake_timeout);
        return connect_telegram_tunnel(targets, upstream, timeout).await;
    }

    let (stream, greeting) = upstream.connect_tunnel(target, handshake_timeout).await?;
    Ok((stream, greeting, target.to_string()))
}

/// Destinos de fallback para una IP literal de Telegram en `host:puerto`.
fn telegram_targets(target: &str) -> Option<[String; 2]> {
    let (host, port) = split_host_port(target)?;
    let ip: IpAddr = host.parse().ok()?;
    proxy_targets(SocketAddr::new(ip, port))
}

/// Conecta al destino original con un puerto de origen reservado.
///
/// iptables excluye ese rango de la redirección, así que el tráfico no TLS
/// sigue intacto aunque un cliente VPN use el puerto 443 con su protocolo.
#[cfg(target_os = "linux")]
async fn connect_passthrough(target: SocketAddr) -> io::Result<TcpStream> {
    use crate::transparent::{PASSTHROUGH_PORT_END, PASSTHROUGH_PORT_START};

    let stream = tokio::task::spawn_blocking(move || {
        let domain = if target.is_ipv4() {
            Domain::IPV4
        } else {
            Domain::IPV6
        };
        let bind_ip = if target.is_ipv4() {
            IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED)
        } else {
            IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED)
        };

        for port in PASSTHROUGH_PORT_START..=PASSTHROUGH_PORT_END {
            let socket = Socket::new(domain, Type::STREAM, Some(Protocol::TCP))?;
            // Sin reutilización: dos sockets en el mismo puerto harían que el
            // segundo `connect()` fallara con `EADDRNOTAVAIL`.
            if socket.bind(&SocketAddr::new(bind_ip, port).into()).is_err() {
                continue;
            }
            socket.connect(&target.into())?;
            socket.set_nonblocking(true)?;
            return Ok::<std::net::TcpStream, io::Error>(socket.into());
        }

        Err(io::Error::new(
            io::ErrorKind::AddrInUse,
            "sin puertos libres para el reenvío directo",
        ))
    })
    .await
    .map_err(io::Error::other)??;

    TcpStream::from_std(stream)
}

#[derive(Clone, Copy)]
enum ListenerMode {
    Proxy,
    #[cfg(target_os = "linux")]
    TransparentTls,
}

async fn accept_loop(
    listener: TcpListener,
    mode: ListenerMode,
    mut shutdown_rx: oneshot::Receiver<()>,
    upstream: Arc<UpstreamProxy>,
    stats: Arc<StatsInner>,
    limiter: Arc<Semaphore>,
    local_addr: SocketAddr,
) {
    let mut connections = JoinSet::new();

    loop {
        tokio::select! {
            _ = &mut shutdown_rx => {
                debug!("señal de apagado recibida");
                break;
            }
            joined = connections.join_next(), if !connections.is_empty() => {
                if let Some(Err(error)) = joined {
                    warn!(%error, "una conexión terminó con error");
                }
            }
            accepted = listener.accept() => {
                match accepted {
                    Ok((stream, peer)) => {
                        let permit = match Arc::clone(&limiter).try_acquire_owned() {
                            Ok(permit) => permit,
                            Err(_) => {
                                debug!(%peer, "límite de conexiones alcanzado");
                                continue;
                            }
                        };
                        let upstream = Arc::clone(&upstream);
                        let stats = Arc::clone(&stats);
                        connections.spawn(async move {
                            let _permit = permit;
                            match mode {
                                ListenerMode::Proxy => {
                                    handle_connection(stream, peer, local_addr, upstream, stats).await;
                                }
                                #[cfg(target_os = "linux")]
                                ListenerMode::TransparentTls => {
                                    stats.connections.fetch_add(1, Ordering::Relaxed);
                                    stats.active.fetch_add(1, Ordering::Relaxed);
                                    let _active = ActiveGuard(&stats);
                                    if let Err(error) =
                                        handle_transparent(stream, local_addr, &upstream, &stats)
                                            .await
                                    {
                                        debug!(%peer, %error, "conexión transparente cerrada");
                                    }
                                }
                            }
                        });
                    }
                    Err(error) => {
                        warn!(%error, "falló accept()");
                        tokio::time::sleep(ACCEPT_BACKOFF).await;
                    }
                }
            }
        }
    }

    // Al desconectar se cierran también los túneles abiertos.
    connections.shutdown().await;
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

    /// ¿Siguen vivos todos los bucles que aceptan conexiones?
    pub fn is_alive(&self) -> bool {
        !self.joins.is_empty() && self.joins.iter().all(|join| !join.is_finished())
    }

    /// Detiene el proxy y espera a que los bucles y las conexiones terminen.
    pub async fn shutdown(mut self) {
        for tx in self.shutdowns.drain(..) {
            let _ = tx.send(());
        }
        for join in self.joins.drain(..) {
            let _ = join.await;
        }
        info!("proxy local detenido");
    }
}

impl Drop for RunningServer {
    fn drop(&mut self) {
        for tx in self.shutdowns.drain(..) {
            let _ = tx.send(());
        }
        for join in self.joins.drain(..) {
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
    let _ = stream.set_nodelay(true);

    let mut first = [0u8; 1];
    match timeout(HANDSHAKE_TIMEOUT, stream.peek(&mut first)).await {
        Ok(Ok(1..)) => {}
        _ => return,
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

/// Atiende una conexión capturada por iptables.
///
/// HTTP plano en el puerto 80 se reenvía al proxy de la UPR con
/// `Proxy-Authorization`. En el 443 (y TLS en cualquier puerto) el nombre del
/// SNI viaja en el `CONNECT`; el tráfico MTProto de Telegram usa el alias del
/// data center y el resto de tráfico no-TLS sigue directo al destino original.
#[cfg(target_os = "linux")]
async fn handle_transparent(
    client: TcpStream,
    local_addr: SocketAddr,
    upstream: &UpstreamProxy,
    stats: &StatsInner,
) -> Result<(), HandlerError> {
    let target = original_dst(&client)?;
    let mut first = [0u8; 1];
    let peeked = timeout(HANDSHAKE_TIMEOUT, client.peek(&mut first))
        .await
        .map_err(|_| {
            HandlerError::Protocol("tiempo agotado leyendo el primer byte".to_string())
        })??;

    if peeked == 0 {
        return Ok(());
    }

    if target.port() == 80 && first[0] != 0x16 {
        return handle_http(client, local_addr, upstream, stats).await;
    }

    handle_transparent_tls(client, target, upstream, stats).await
}

#[cfg(target_os = "linux")]
async fn handle_transparent_tls(
    mut client: TcpStream,
    target: SocketAddr,
    upstream: &UpstreamProxy,
    stats: &StatsInner,
) -> Result<(), HandlerError> {
    let _ = client.set_nodelay(true);

    let initial = timeout(HANDSHAKE_TIMEOUT, read_initial_record(&mut client))
        .await
        .map_err(|_| {
            HandlerError::Protocol("tiempo agotado leyendo el primer registro".to_string())
        })??;

    match initial {
        InitialRecord::Raw(raw) => {
            if let Some(targets) = proxy_targets(target) {
                match connect_telegram_tunnel(targets, upstream, TELEGRAM_CONNECT_TIMEOUT).await {
                    Ok((mut server, greeting, proxy_target)) => {
                        debug!(%target, %proxy_target, "reenvío no-TLS por proxy UPR");

                        if !greeting.is_empty() {
                            client.write_all(&greeting).await?;
                            stats
                                .bytes_down
                                .fetch_add(greeting.len() as u64, Ordering::Relaxed);
                        }

                        server.write_all(&raw).await?;
                        stats
                            .bytes_up
                            .fetch_add(raw.len() as u64, Ordering::Relaxed);
                        relay(client, server, stats).await?;
                    }
                    Err(error) => {
                        warn!(%target, %error, "no se pudo abrir el túnel MTProto");
                    }
                }
            } else {
                debug!(%target, "reenvío directo no-TLS");

                let mut server = connect_passthrough(target).await?;
                server.write_all(&raw).await?;
                stats
                    .bytes_up
                    .fetch_add(raw.len() as u64, Ordering::Relaxed);
                relay(client, server, stats).await?;
            }
        }
        InitialRecord::Tls { hello, leftover } => {
            let Some(host) = tls_sni(&hello) else {
                return Err(HandlerError::Protocol("ClientHello sin SNI".to_string()));
            };
            let target = format!("{host}:{}", target.port());

            match upstream.connect_tunnel(&target, HANDSHAKE_TIMEOUT).await {
                Ok((mut server, greeting)) => {
                    debug!(%target, "túnel transparente abierto");

                    if !greeting.is_empty() {
                        client.write_all(&greeting).await?;
                        stats
                            .bytes_down
                            .fetch_add(greeting.len() as u64, Ordering::Relaxed);
                    }

                    // El saludo completo viaja dentro del túnel: no hay
                    // respuesta HTTP intermedia que lo haya consumido.
                    server.write_all(&hello).await?;
                    stats
                        .bytes_up
                        .fetch_add(hello.len() as u64, Ordering::Relaxed);
                    if !leftover.is_empty() {
                        server.write_all(&leftover).await?;
                        stats
                            .bytes_up
                            .fetch_add(leftover.len() as u64, Ordering::Relaxed);
                    }

                    relay(client, server, stats).await?;
                }
                Err(error) => {
                    warn!(%target, %error, "no se pudo abrir el túnel transparente");
                }
            }
        }
    }

    Ok(())
}

async fn handle_http(
    mut client: TcpStream,
    local_addr: SocketAddr,
    upstream: &UpstreamProxy,
    stats: &StatsInner,
) -> Result<(), HandlerError> {
    let (head, leftover) = timeout(HANDSHAKE_TIMEOUT, read_head(&mut client))
        .await
        .map_err(|_| HandlerError::Protocol("tiempo agotado leyendo la petición".to_string()))??;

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

    if method.eq_ignore_ascii_case("CONNECT") {
        if is_same_endpoint(&target, local_addr) {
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

        return forward_connect(client, &target, leftover, upstream, stats).await;
    }

    // Algunos clientes hablan con el proxy en forma de origen (`GET /ruta`)
    // y mandan el host en `Host`. Se reescribe a URI absoluta.
    let (target, head) = if target.starts_with('/') {
        let Some(host) = header_value(&head, b"host") else {
            write_http_error(
                &mut client,
                400,
                "Bad Request",
                "host-required",
                "La petición no incluye Host ni una URI absoluta.",
            )
            .await?;
            return Ok(());
        };

        let absolute = format!("http://{host}{target}");
        (
            absolute.clone(),
            rewrite_request_line(&head, &method, &absolute),
        )
    } else {
        (target, head)
    };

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

    forward_plain_http(client, &target, head, leftover, upstream, stats).await
}

async fn forward_connect(
    mut client: TcpStream,
    target: &str,
    leftover: Vec<u8>,
    upstream: &UpstreamProxy,
    stats: &StatsInner,
) -> Result<(), HandlerError> {
    if is_ip_literal(target) && telegram_targets(target).is_none() {
        // Squid de la UPR rechaza destinos con IP literal sobre CONNECT.
        warn!(
            target,
            "destino con IP literal; el proxy UPR puede rechazarlo"
        );
    }

    match connect_tunnel_with_telegram_fallback(target, upstream, HANDSHAKE_TIMEOUT).await {
        Ok((mut server, greeting, proxy_target)) => {
            debug!(target, %proxy_target, "túnel CONNECT abierto");
            client
                .write_all(
                    b"HTTP/1.1 200 Connection Established\r\nProxy-Agent: upr-proxy-desktop\r\n\r\n",
                )
                .await?;

            // El upstream pudo entregar datos del destino junto al `200`.
            if !greeting.is_empty() {
                client.write_all(&greeting).await?;
                stats
                    .bytes_down
                    .fetch_add(greeting.len() as u64, Ordering::Relaxed);
            }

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
            let _ = server.set_nodelay(true);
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

enum Socks5Request {
    Connect(String),
    Rejected,
}

async fn handle_socks5(
    mut client: TcpStream,
    upstream: &UpstreamProxy,
    stats: &StatsInner,
) -> Result<(), HandlerError> {
    let request = timeout(HANDSHAKE_TIMEOUT, socks5_handshake(&mut client))
        .await
        .map_err(|_| HandlerError::Protocol("tiempo agotado en el saludo SOCKS5".to_string()))??;

    let Socks5Request::Connect(target) = request else {
        return Ok(());
    };

    match connect_tunnel_with_telegram_fallback(&target, upstream, HANDSHAKE_TIMEOUT).await {
        Ok((server, greeting, proxy_target)) => {
            debug!(%target, %proxy_target, "túnel SOCKS5 abierto");
            write_socks5_reply(&mut client, 0x00).await?;
            if !greeting.is_empty() {
                client.write_all(&greeting).await?;
                stats
                    .bytes_down
                    .fetch_add(greeting.len() as u64, Ordering::Relaxed);
            }
            relay(client, server, stats).await?;
        }
        Err(error) => {
            warn!(target, %error, "SOCKS5 no pudo abrir el túnel");
            write_socks5_reply(&mut client, socks5_reply(&error)).await?;
        }
    }

    Ok(())
}

/// Código de respuesta SOCKS5 para un error del upstream.
fn socks5_reply(error: &UpstreamError) -> u8 {
    match error {
        UpstreamError::AuthRequired => 0x02,   // no permitido
        UpstreamError::Connect { .. } => 0x04, // host inalcanzable
        UpstreamError::Timeout(_) => 0x06,     // tiempo agotado
        UpstreamError::Status { .. } => 0x02,  // rechazado por el proxy
        UpstreamError::Protocol(_) | UpstreamError::Io(_) => 0x05, // conexión rechazada
    }
}

async fn socks5_handshake(client: &mut TcpStream) -> Result<Socks5Request, HandlerError> {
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

    // Sin autenticación local: el proxy solo escucha en la interfaz local.
    if !methods.contains(&0x00) {
        client.write_all(&[SOCKS5_VERSION, 0xFF]).await?;
        return Ok(Socks5Request::Rejected);
    }
    client.write_all(&[SOCKS5_VERSION, 0x00]).await?;

    let mut request = [0u8; 4];
    client.read_exact(&mut request).await?;

    let command = request[1];
    let address_type = request[3];

    if command != SOCKS5_CMD_CONNECT {
        write_socks5_reply(client, 0x07).await?; // comando no soportado
        return Ok(Socks5Request::Rejected);
    }

    let host = match address_type {
        0x01 => {
            let mut octets = [0u8; 4];
            client.read_exact(&mut octets).await?;
            std::net::Ipv4Addr::from(octets).to_string()
        }
        0x03 => {
            let length = client.read_u8().await? as usize;
            if length == 0 {
                write_socks5_reply(client, 0x08).await?;
                return Ok(Socks5Request::Rejected);
            }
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
            write_socks5_reply(client, 0x08).await?; // tipo de dirección no soportado
            return Err(HandlerError::Protocol(format!(
                "tipo de dirección SOCKS5 desconocido: {other}"
            )));
        }
    };

    let port = client.read_u16().await?;
    Ok(Socks5Request::Connect(format_authority(&host, port)))
}

/// Da formato `host:puerto`, con corchetes cuando el host es IPv6.
fn format_authority(host: &str, port: u16) -> String {
    if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

/// Copia datos en ambas direcciones y cuenta los bytes.
///
/// Cierra cada mitad al recibir EOF para permitir el cierre ordenado y corta
/// la conexión completa si pasa demasiado tiempo sin tráfico en ninguna
/// dirección.
async fn relay(client: TcpStream, server: TcpStream, stats: &StatsInner) -> io::Result<()> {
    let (mut client_read, mut client_write) = tokio::io::split(client);
    let (mut server_read, mut server_write) = tokio::io::split(server);

    let mut up_buffer = vec![0u8; RELAY_BUFFER];
    let mut down_buffer = vec![0u8; RELAY_BUFFER];
    let mut client_open = true;
    let mut server_open = true;

    let idle = tokio::time::sleep(IDLE_TIMEOUT);
    tokio::pin!(idle);

    loop {
        if !client_open && !server_open {
            return Ok(());
        }

        tokio::select! {
            _ = &mut idle => {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "conexión inactiva durante demasiado tiempo",
                ));
            }
            read = client_read.read(&mut up_buffer), if client_open => {
                match read {
                    Ok(0) => {
                        client_open = false;
                        let _ = server_write.shutdown().await;
                    }
                    Ok(n) => {
                        server_write.write_all(&up_buffer[..n]).await?;
                        stats.bytes_up.fetch_add(n as u64, Ordering::Relaxed);
                        idle.as_mut().reset(tokio::time::Instant::now() + IDLE_TIMEOUT);
                    }
                    Err(error) if is_disconnect(&error) => {
                        client_open = false;
                        let _ = server_write.shutdown().await;
                    }
                    Err(error) => return Err(error),
                }
            }
            read = server_read.read(&mut down_buffer), if server_open => {
                match read {
                    Ok(0) => {
                        server_open = false;
                        let _ = client_write.shutdown().await;
                    }
                    Ok(n) => {
                        client_write.write_all(&down_buffer[..n]).await?;
                        stats.bytes_down.fetch_add(n as u64, Ordering::Relaxed);
                        idle.as_mut().reset(tokio::time::Instant::now() + IDLE_TIMEOUT);
                    }
                    Err(error) if is_disconnect(&error) => {
                        server_open = false;
                        let _ = client_write.shutdown().await;
                    }
                    Err(error) => return Err(error),
                }
            }
        }
    }
}

fn is_disconnect(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::BrokenPipe
            | io::ErrorKind::NotConnected
    )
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
        UpstreamError::Timeout(_) => {
            write_http_error(
                client,
                504,
                "Gateway Timeout",
                "upstream-timeout",
                &error.to_string(),
            )
            .await
        }
        UpstreamError::Connect { .. } => {
            write_http_error(
                client,
                502,
                "Bad Gateway",
                "upstream-unreachable",
                &error.to_string(),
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

/// Valor de una cabecera HTTP, sin distinguir mayúsculas.
fn header_value(head: &[u8], name: &[u8]) -> Option<String> {
    for line in head.split(|b| *b == b'\n').skip(1) {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.is_empty() {
            break;
        }
        let Some(colon) = line.iter().position(|b| *b == b':') else {
            continue;
        };
        let (key, value) = line.split_at(colon);
        if key.trim_ascii().eq_ignore_ascii_case(name) {
            return Some(String::from_utf8_lossy(&value[1..]).trim().to_string());
        }
    }
    None
}

/// Sustituye la línea de petición por otra con URI absoluta.
fn rewrite_request_line(head: &[u8], method: &str, target: &str) -> Vec<u8> {
    let line_end = head
        .iter()
        .position(|b| *b == b'\r' || *b == b'\n')
        .unwrap_or(head.len());
    let original = String::from_utf8_lossy(&head[..line_end]);
    let version = original
        .split_whitespace()
        .nth(2)
        .unwrap_or("HTTP/1.1")
        .to_string();

    let mut skip = line_end;
    if head.get(skip) == Some(&b'\r') {
        skip += 1;
    }
    if head.get(skip) == Some(&b'\n') {
        skip += 1;
    }

    let mut out = Vec::with_capacity(head.len() + target.len());
    out.extend_from_slice(method.as_bytes());
    out.push(b' ');
    out.extend_from_slice(target.as_bytes());
    out.push(b' ');
    out.extend_from_slice(version.as_bytes());
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(&head[skip..]);
    out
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

/// ¿El destino apunta a este mismo proxy? Evita el bucle infinito cuando el
/// sistema operativo apunta al proxy local y una petición vuelve a él.
fn is_same_endpoint(target: &str, local_addr: SocketAddr) -> bool {
    let Some((host, port)) = split_host_port(target) else {
        return false;
    };
    if port != local_addr.port() {
        return false;
    }
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }

    let Ok(ip) = host.parse::<IpAddr>() else {
        return false;
    };

    // Escuchando en `0.0.0.0` o `::`, cualquier dirección local es este proxy.
    if local_addr.ip().is_unspecified() {
        return is_loopback(ip) || ip == local_addr.ip();
    }
    if ip == local_addr.ip() {
        return true;
    }

    // `::1` y `127.0.0.1` son el mismo equipo.
    is_loopback(ip) && is_loopback(local_addr.ip())
}

fn is_loopback(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_loopback(),
        IpAddr::V6(ip) => ip.is_loopback(),
    }
}

/// Detección simple de IP literal en `host:puerto` (IPv4 o IPv6 entre corchetes).
fn is_ip_literal(target: &str) -> bool {
    let host = match split_host_port(target) {
        Some((host, _)) => host,
        None => target,
    };

    host.parse::<std::net::IpAddr>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn passthrough_uses_distinct_source_ports() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let target = listener.local_addr().unwrap();

        let (first, second) =
            tokio::join!(connect_passthrough(target), connect_passthrough(target));
        let first = first.unwrap();
        let second = second.unwrap();

        assert_ne!(
            first.local_addr().unwrap().port(),
            second.local_addr().unwrap().port()
        );
    }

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
    fn maps_telegram_literal_targets_to_dc_alias() {
        assert_eq!(
            telegram_targets("149.154.175.51:443"),
            Some([
                "149.154.175.51:443".to_string(),
                "pluto.telegram.org:443".to_string(),
            ])
        );
        assert_eq!(
            telegram_targets("[::ffff:149.154.167.41]:443"),
            Some([
                "[::ffff:149.154.167.41]:443".to_string(),
                "venus.telegram.org:443".to_string(),
            ])
        );
        assert_eq!(telegram_targets("github.com:443"), None);
        assert_eq!(telegram_targets("149.154.175.60:443"), None);
    }

    #[test]
    fn brackets_ipv6_authorities() {
        assert_eq!(format_authority("::1", 443), "[::1]:443");
        assert_eq!(format_authority("example.com", 443), "example.com:443");
    }

    #[test]
    fn detects_self_target() {
        let local = "127.0.0.1:8081".parse().unwrap();
        assert!(is_same_endpoint("127.0.0.1:8081", local));
        assert!(is_same_endpoint("localhost:8081", local));
        assert!(is_same_endpoint("[::1]:8081", local));
        assert!(!is_same_endpoint("proxy.upr.edu.cu:8080", local));
        assert!(!is_same_endpoint("127.0.0.1:8082", local));
    }

    #[test]
    fn detects_self_target_in_absolute_uri() {
        let local = "127.0.0.1:8081".parse().unwrap();
        let target = authority_of_uri("http://127.0.0.1:8081/x").unwrap();
        assert!(is_same_endpoint(&target, local));
    }

    #[test]
    fn detects_self_target_when_listening_on_every_interface() {
        let local = "0.0.0.0:8081".parse().unwrap();
        assert!(is_same_endpoint("127.0.0.1:8081", local));
        assert!(is_same_endpoint("[::1]:8081", local));
        assert!(!is_same_endpoint("proxy.upr.edu.cu:8081", local));
    }

    #[test]
    fn maps_upstream_errors_to_socks5_replies() {
        assert_eq!(socks5_reply(&UpstreamError::AuthRequired), 0x02);
        assert_eq!(socks5_reply(&UpstreamError::Timeout("x")), 0x06);
        assert_eq!(
            socks5_reply(&UpstreamError::Connect {
                host: "x".into(),
                port: 1,
                source: io::Error::other("x"),
            }),
            0x04
        );
    }

    #[test]
    fn reads_request_line() {
        assert_eq!(
            first_line(b"CONNECT example.com:443 HTTP/1.1\r\nHost: x\r\n\r\n"),
            "CONNECT example.com:443 HTTP/1.1"
        );
    }

    #[test]
    fn reads_header_case_insensitively() {
        let head = b"GET / HTTP/1.1\r\nHost: ejemplo.com:8080\r\nX: y\r\n\r\n";
        assert_eq!(
            header_value(head, b"host").as_deref(),
            Some("ejemplo.com:8080")
        );
        assert_eq!(header_value(head, b"missing"), None);
    }

    #[test]
    fn rewrites_origin_form_into_absolute_uri() {
        let head = b"GET /ruta?q=1 HTTP/1.1\r\nHost: ejemplo.com\r\n\r\n";
        let rewritten = rewrite_request_line(head, "GET", "http://ejemplo.com/ruta?q=1");
        let text = String::from_utf8(rewritten).unwrap();
        assert_eq!(
            text,
            "GET http://ejemplo.com/ruta?q=1 HTTP/1.1\r\nHost: ejemplo.com\r\n\r\n"
        );
    }
}

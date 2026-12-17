//! Captura transparente completa mediante un dispositivo TUN en Windows y macOS.
//!
//! El flujo es el mismo que el de la app Android: un túnel TUN recibe todo el
//! tráfico IPv4 de las aplicaciones y un stack de red en espacio de usuario
//! (`netstack-smoltcp`) acepta las conexiones TCP y los datagramas UDP. Las
//! conexiones TLS se abren contra el proxy de la UPR usando el SNI; HTTP plano
//! se reenvía con `Proxy-Authorization`; el resto de TCP sigue directo por la
//! interfaz física y UDP se reenvía directo (salvo QUIC en 443, que se deja
//! caer para que el navegador vuelva a TLS sobre TCP).
//!
//! El TUN, las rutas y los sockets de salida necesitan permisos de
//! administrador. Por eso la interfaz lanza una copia de sí misma con
//! `--capture-helper` elevada (UAC en Windows, `osascript` en macOS). La
//! configuración, incluidas las credenciales, viaja sólo por un socket TCP en
//! `127.0.0.1` y nunca aparece en la línea de comandos ni en disco. Un
//! vigilante hijo limpia las rutas si el ayudante muere de golpe.

use std::io::{self, BufRead, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use futures::{SinkExt, StreamExt};
use netstack_smoltcp::{StackBuilder, UdpSocket};
use serde::{Deserialize, Serialize};
use tokio::io::{
    AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt,
    BufReader as AsyncBufReader,
};
use tokio::net::TcpStream;
use tokio::sync::{Semaphore, mpsc, watch};
use tokio::time::timeout;
use tracing::{debug, info, warn};
#[cfg(target_os = "windows")]
use tun::Layer;
use tun::{AbstractDevice, Configuration};

use crate::config::{FALLBACK_HOST, is_upr_proxy_host};
use crate::telegram::proxy_targets;
use crate::upstream::UpstreamProxy;
use crate::wire::{InitialRecord, read_head, read_initial_record, tls_sni};
use crate::{Config, ProxyStats};

/// Argumento oculto con el que la app se relanza como ayudante privilegiado.
pub const HELPER_FLAG: &str = "--capture-helper";
/// Argumento oculto del vigilante que limpia rutas si el ayudante muere.
pub const WATCHDOG_FLAG: &str = "--capture-watchdog";

const TUN_ADDRESS: Ipv4Addr = Ipv4Addr::new(10, 10, 10, 2);
const TUN_GATEWAY: Ipv4Addr = Ipv4Addr::new(10, 10, 10, 1);
const TUN_NETMASK: Ipv4Addr = Ipv4Addr::new(255, 255, 255, 0);
#[cfg(target_os = "macos")]
const TUN_SUBNET: &str = "10.10.10.0/24";
const TUN_MTU: u16 = 1500;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(20);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const TELEGRAM_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const IDLE_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const RELAY_BUFFER: usize = 16 * 1024;
const MAX_CONNECTIONS: usize = 512;
const UDP_IDLE_TIMEOUT: Duration = Duration::from_secs(60);
#[cfg(target_os = "macos")]
const ACCEPT_TIMEOUT: Duration = Duration::from_secs(120);
#[cfg(target_os = "windows")]
const ACCEPT_TIMEOUT: Duration = Duration::from_secs(30);
const SETUP_TIMEOUT: Duration = Duration::from_secs(60);
const STOP_TIMEOUT: Duration = Duration::from_secs(8);
const STATS_INTERVAL: Duration = Duration::from_secs(1);
/// Redes privadas y de enlace local que nunca deben entrar al túnel.
const BYPASS_NETWORKS: &[&str] = &[
    "10.0.0.0/8",
    "172.16.0.0/12",
    "192.168.0.0/16",
    "169.254.0.0/16",
    "224.0.0.0/4",
];

/// Mensajes que el ayudante envía a la interfaz por el socket de control.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HelperEvent {
    Ready {
        tun: String,
    },
    Error {
        message: String,
    },
    Stats {
        connections: u64,
        active: u64,
        bytes_up: u64,
        bytes_down: u64,
    },
    Stopped,
}

/// Órdenes de la interfaz al ayudante.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HelperCommand {
    Shutdown,
}

/// Orden de limpieza ejecutable por el vigilante sin credenciales ni shell.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct WatchdogCommand {
    program: String,
    args: Vec<String>,
}

/// Lista de rutas a borrar si el ayudante muere. La ejecuta el vigilante y
/// también la limpieza normal; los errores se ignoran para ser idempotente.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct WatchdogSpec {
    commands: Vec<WatchdogCommand>,
}

/// Contadores compartidos entre el stack capturado y la interfaz.
#[derive(Debug)]
struct CaptureCounters {
    connections: AtomicU64,
    active: AtomicU64,
    bytes_up: AtomicU64,
    bytes_down: AtomicU64,
}

impl CaptureCounters {
    fn new() -> Self {
        Self {
            connections: AtomicU64::new(0),
            active: AtomicU64::new(0),
            bytes_up: AtomicU64::new(0),
            bytes_down: AtomicU64::new(0),
        }
    }

    fn set(&self, connections: u64, active: u64, bytes_up: u64, bytes_down: u64) {
        self.connections.store(connections, Ordering::Relaxed);
        self.active.store(active, Ordering::Relaxed);
        self.bytes_up.store(bytes_up, Ordering::Relaxed);
        self.bytes_down.store(bytes_down, Ordering::Relaxed);
    }
}

struct ActiveGuard<'a>(&'a CaptureCounters);

impl Drop for ActiveGuard<'_> {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Ejecuta el ayudante privilegiado. Devuelve el código de salida del proceso.
pub fn run_helper_cli(port: u16, token: &str) -> i32 {
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(_) => return 3,
    };
    runtime.block_on(helper_main(port, token.to_string()))
}

/// Punto de entrada del vigilante de limpieza.
pub fn run_watchdog_cli(spec_json: &str) -> i32 {
    // El vigilante vive mientras el stdin del ayudante siga abierto. Al morir
    // el ayudante (incluso por SIGKILL) el pipe se cierra sin aviso y toca
    // limpiar. Si el ayudante terminó ordenadamente escribe `clean` antes de
    // cerrar el pipe para que el vigilante no repita la limpieza.
    let mut sink = String::new();
    let _ = io::stdin().read_to_string(&mut sink);
    if sink.trim() == "clean" {
        return 0;
    }
    let Ok(spec) = serde_json::from_str::<WatchdogSpec>(spec_json) else {
        return 2;
    };
    run_cleanup_commands(&spec.commands);
    0
}

async fn helper_main(port: u16, token: String) -> i32 {
    let stream = match TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await {
        Ok(stream) => stream,
        Err(_) => return 3,
    };
    let (read_half, mut write_half) = stream.into_split();

    if write_half
        .write_all(format!("{token}\n").as_bytes())
        .await
        .is_err()
    {
        return 3;
    }

    let mut reader = AsyncBufReader::new(read_half);
    let mut line = String::new();
    match reader.read_line(&mut line).await {
        Ok(0) | Err(_) => return 3,
        Ok(_) => {}
    }
    let config: Config = match serde_json::from_str(line.trim()) {
        Ok(config) => config,
        Err(_) => return 3,
    };
    // No conservar una segunda copia de las credenciales durante toda la sesión.
    drop(line);

    let (event_tx, mut event_rx) = mpsc::unbounded_channel::<HelperEvent>();
    let writer = tokio::spawn(async move {
        while let Some(event) = event_rx.recv().await {
            let Ok(mut payload) = serde_json::to_string(&event) else {
                continue;
            };
            payload.push('\n');
            if write_half.write_all(payload.as_bytes()).await.is_err() {
                break;
            }
            let _ = write_half.flush().await;
        }
    });

    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    tokio::spawn(async move {
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line).await {
                Ok(0) | Err(_) => {
                    let _ = shutdown_tx.send(true);
                    break;
                }
                Ok(_) => {
                    if matches!(
                        serde_json::from_str::<HelperCommand>(line.trim()),
                        Ok(HelperCommand::Shutdown)
                    ) {
                        let _ = shutdown_tx.send(true);
                        break;
                    }
                }
            }
        }
    });

    let result = run_capture_session(config, shutdown_rx, event_tx.clone()).await;
    let code = match result {
        Ok(()) => {
            let _ = event_tx.send(HelperEvent::Stopped);
            0
        }
        Err(message) => {
            let _ = event_tx.send(HelperEvent::Error { message });
            2
        }
    };
    drop(event_tx);
    let _ = timeout(Duration::from_secs(2), writer).await;
    code
}

async fn run_capture_session(
    config: Config,
    mut shutdown: watch::Receiver<bool>,
    events: mpsc::UnboundedSender<HelperEvent>,
) -> Result<(), String> {
    let upstream = Arc::new(UpstreamProxy::new(
        config.upstream_host.clone(),
        config.upstream_port,
        config.credentials.clone(),
    ));
    let setup = platform::setup(&config)?;
    let platform::PlatformSetup {
        device,
        physical,
        mut cleanup,
        tun_name,
    } = setup;

    let _ = events.send(HelperEvent::Ready {
        tun: tun_name.clone(),
    });
    info!(tun = %tun_name, "captura transparente TUN iniciada");

    let counters = Arc::new(CaptureCounters::new());
    let stats_events = events.clone();
    let stats_counters = Arc::clone(&counters);
    let stats_task = tokio::spawn(async move {
        let mut ticker = tokio::time::interval(STATS_INTERVAL);
        loop {
            ticker.tick().await;
            let event = HelperEvent::Stats {
                connections: stats_counters.connections.load(Ordering::Relaxed),
                active: stats_counters.active.load(Ordering::Relaxed),
                bytes_up: stats_counters.bytes_up.load(Ordering::Relaxed),
                bytes_down: stats_counters.bytes_down.load(Ordering::Relaxed),
            };
            if stats_events.send(event).is_err() {
                break;
            }
        }
    });

    let result = run_stack(
        device,
        physical,
        upstream,
        Arc::clone(&counters),
        &mut shutdown,
    )
    .await;
    stats_task.abort();
    cleanup.run();
    match result {
        Ok(()) => {
            info!("captura transparente TUN detenida");
            Ok(())
        }
        Err(error) => Err(format!("la captura transparente se detuvo: {error}")),
    }
}

/// Crea un proceso auxiliar sin abrir ventana de consola en Windows.
fn quiet_command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let command = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut command = command;
        command.creation_flags(CREATE_NO_WINDOW);
        command
    }
    #[cfg(not(target_os = "windows"))]
    {
        command
    }
}

struct CleanupGuard {
    commands: Vec<WatchdogCommand>,
    watchdog: Option<Child>,
    watchdog_stdin: Option<ChildStdin>,
    done: bool,
}

impl CleanupGuard {
    fn new(commands: Vec<WatchdogCommand>) -> Self {
        Self {
            commands,
            watchdog: None,
            watchdog_stdin: None,
            done: false,
        }
    }

    /// Lanza el vigilante que limpiará si este proceso muere de golpe.
    fn arm(&mut self) -> Result<(), String> {
        let exe = std::env::current_exe()
            .map_err(|error| format!("no se pudo localizar el ejecutable: {error}"))?;
        let spec = serde_json::to_string(&WatchdogSpec {
            commands: self.commands.clone(),
        })
        .map_err(|error| format!("no se pudo preparar la limpieza: {error}"))?;
        let mut child = quiet_command(exe)
            .arg(WATCHDOG_FLAG)
            .arg(spec)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("no se pudo lanzar el vigilante de rutas: {error}"))?;
        self.watchdog_stdin = child.stdin.take();
        self.watchdog = Some(child);
        Ok(())
    }

    /// Quita las rutas en orden inverso: primero las que llevan tráfico al TUN
    /// y después las exclusiones, para no dejar ni un instante tráfico
    /// blackholeado.
    fn run(&mut self) {
        if self.done {
            return;
        }
        self.done = true;
        run_cleanup_commands(&self.commands);
        if let Some(mut stdin) = self.watchdog_stdin.take() {
            let _ = stdin.write_all(b"clean\n");
            let _ = stdin.flush();
        }
        if let Some(mut child) = self.watchdog.take() {
            let deadline = Instant::now() + Duration::from_secs(2);
            loop {
                match child.try_wait() {
                    Ok(Some(_)) => break,
                    Ok(None) if Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    _ => {
                        let _ = child.kill();
                        let _ = child.wait();
                        break;
                    }
                }
            }
        }
    }
}

impl Drop for CleanupGuard {
    fn drop(&mut self) {
        self.run();
    }
}

fn run_cleanup_commands(commands: &[WatchdogCommand]) {
    for command in commands.iter().rev() {
        let _ = quiet_command(&command.program)
            .args(&command.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

// ---------------------------------------------------------------------------
// Stack de red en espacio de usuario
// ---------------------------------------------------------------------------

async fn run_stack(
    device: tun::AsyncDevice,
    physical: platform::PhysicalIface,
    upstream: Arc<UpstreamProxy>,
    counters: Arc<CaptureCounters>,
    shutdown: &mut watch::Receiver<bool>,
) -> io::Result<()> {
    let builder = StackBuilder::default()
        .enable_tcp(true)
        .enable_udp(true)
        .enable_icmp(true)
        .mtu(TUN_MTU as usize);
    let (stack, runner, udp_socket, tcp_listener) = builder.build()?;
    if let Some(runner) = runner {
        tokio::spawn(runner);
    }
    let tcp_listener = tcp_listener.ok_or_else(|| io::Error::other("stack sin TCP"))?;
    let udp_socket = udp_socket.ok_or_else(|| io::Error::other("stack sin UDP"))?;

    let framed = device.into_framed();
    let (mut tun_sink, mut tun_stream) = framed.split();
    let (mut stack_sink, mut stack_stream) = stack.split();

    let mut pump_down = tokio::spawn(async move {
        while let Some(packet) = stack_stream.next().await {
            match packet {
                Ok(packet) => {
                    if tun_sink.send(packet).await.is_err() {
                        break;
                    }
                }
                Err(error) => {
                    debug!(%error, "lectura del stack falló");
                    break;
                }
            }
        }
    });
    let mut pump_up = tokio::spawn(async move {
        while let Some(packet) = tun_stream.next().await {
            match packet {
                Ok(packet) => {
                    if stack_sink.send(packet).await.is_err() {
                        break;
                    }
                }
                Err(error) => {
                    debug!(%error, "lectura del TUN falló");
                    break;
                }
            }
        }
    });

    let tcp_loop = tcp_loop(
        tcp_listener,
        Arc::clone(&upstream),
        physical.clone(),
        Arc::clone(&counters),
        shutdown.clone(),
    );
    let udp_loop = udp_loop(udp_socket, physical.clone(), shutdown.clone());
    tokio::pin!(tcp_loop);
    tokio::pin!(udp_loop);

    let outcome = tokio::select! {
        _ = shutdown.changed() => Ok(()),
        _ = &mut pump_up => Err(io::Error::other("el túnel TUN dejó de recibir paquetes")),
        _ = &mut pump_down => Err(io::Error::other("el túnel TUN dejó de enviar paquetes")),
        _ = &mut tcp_loop => Err(io::Error::other("el bucle TCP de captura terminó")),
        _ = &mut udp_loop => Err(io::Error::other("el bucle UDP de captura terminó")),
    };
    pump_up.abort();
    pump_down.abort();
    outcome
}

async fn tcp_loop(
    mut listener: netstack_smoltcp::TcpListener,
    upstream: Arc<UpstreamProxy>,
    physical: platform::PhysicalIface,
    counters: Arc<CaptureCounters>,
    mut shutdown: watch::Receiver<bool>,
) {
    let limiter = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    loop {
        tokio::select! {
            _ = shutdown.changed() => break,
            item = listener.next() => {
                let Some((stream, _local, remote)) = item else { break; };
                let Ok(permit) = Arc::clone(&limiter).try_acquire_owned() else {
                    debug!(%remote, "límite de conexiones capturadas alcanzado");
                    continue;
                };
                let upstream = Arc::clone(&upstream);
                let physical = physical.clone();
                let counters = Arc::clone(&counters);
                tokio::spawn(async move {
                    let _permit = permit;
                    counters.connections.fetch_add(1, Ordering::Relaxed);
                    counters.active.fetch_add(1, Ordering::Relaxed);
                    let _active = ActiveGuard(&counters);
                    if let Err(error) = handle_tcp(stream, remote, &upstream, &physical, &counters).await {
                        debug!(%remote, %error, "conexión capturada cerrada");
                    }
                });
            }
        }
    }
}

async fn handle_tcp<S>(
    mut client: S,
    remote: SocketAddr,
    upstream: &UpstreamProxy,
    physical: &platform::PhysicalIface,
    counters: &CaptureCounters,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    if remote.port() == 80 {
        return handle_http80(client, upstream, counters).await;
    }

    let initial = timeout(HANDSHAKE_TIMEOUT, read_initial_record(&mut client))
        .await
        .map_err(|_| {
            io::Error::new(
                io::ErrorKind::TimedOut,
                "tiempo agotado leyendo el primer registro",
            )
        })??;

    match initial {
        InitialRecord::Tls { hello, leftover } => {
            let Some(host) = tls_sni(&hello).filter(|host| is_valid_hostname(host)) else {
                return passthrough_tcp(
                    client,
                    remote,
                    physical,
                    counters,
                    Some((&hello, &leftover)),
                )
                .await;
            };
            let target = format!("{host}:{}", remote.port());
            match upstream.connect_tunnel(&target, HANDSHAKE_TIMEOUT).await {
                Ok((mut server, greeting)) => {
                    debug!(%target, %remote, "túnel TLS capturado");
                    if !greeting.is_empty() {
                        client.write_all(&greeting).await?;
                        counters
                            .bytes_down
                            .fetch_add(greeting.len() as u64, Ordering::Relaxed);
                    }
                    server.write_all(&hello).await?;
                    let mut sent = hello.len() as u64;
                    if !leftover.is_empty() {
                        server.write_all(&leftover).await?;
                        sent += leftover.len() as u64;
                    }
                    counters.bytes_up.fetch_add(sent, Ordering::Relaxed);
                    relay(client, server, counters).await
                }
                Err(error) => {
                    warn!(%target, %remote, %error, "no se pudo abrir el túnel TLS capturado");
                    Err(io::Error::other(error.to_string()))
                }
            }
        }
        InitialRecord::Raw(raw) => {
            if remote.port() == 443
                && let Some(targets) = proxy_targets(remote)
            {
                match connect_telegram(targets, upstream).await {
                    Ok((mut server, greeting, target)) => {
                        debug!(%remote, %target, "MTProto capturado por el proxy UPR");
                        if !greeting.is_empty() {
                            client.write_all(&greeting).await?;
                            counters
                                .bytes_down
                                .fetch_add(greeting.len() as u64, Ordering::Relaxed);
                        }
                        server.write_all(&raw).await?;
                        counters
                            .bytes_up
                            .fetch_add(raw.len() as u64, Ordering::Relaxed);
                        return relay(client, server, counters).await;
                    }
                    Err(error) => {
                        warn!(%remote, %error, "falló el túnel MTProto; se intenta reenvío directo");
                    }
                }
            }
            passthrough_tcp(client, remote, physical, counters, Some((&raw, &[]))).await
        }
    }
}

async fn connect_telegram(
    targets: [String; 2],
    upstream: &UpstreamProxy,
) -> Result<(TcpStream, Vec<u8>, String), crate::upstream::UpstreamError> {
    let mut last_error = None;
    for target in targets {
        match upstream
            .connect_tunnel(&target, TELEGRAM_CONNECT_TIMEOUT)
            .await
        {
            Ok((stream, greeting)) => return Ok((stream, greeting, target)),
            Err(error) => last_error = Some(error),
        }
    }
    Err(
        last_error.unwrap_or(crate::upstream::UpstreamError::Timeout(
            "sin destinos MTProto",
        )),
    )
}

async fn passthrough_tcp<S>(
    client: S,
    remote: SocketAddr,
    physical: &platform::PhysicalIface,
    counters: &CaptureCounters,
    initial: Option<(&[u8], &[u8])>,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut server = connect_direct_tcp(remote, physical).await?;
    if let Some((first, second)) = initial {
        let mut sent = 0u64;
        if !first.is_empty() {
            server.write_all(first).await?;
            sent += first.len() as u64;
        }
        if !second.is_empty() {
            server.write_all(second).await?;
            sent += second.len() as u64;
        }
        counters.bytes_up.fetch_add(sent, Ordering::Relaxed);
    }
    debug!(%remote, "reenvío directo de conexión capturada");
    relay(client, server, counters).await
}

async fn connect_direct_tcp(
    remote: SocketAddr,
    physical: &platform::PhysicalIface,
) -> io::Result<TcpStream> {
    let socket = new_physical_tcp_socket(physical)?;
    timeout(CONNECT_TIMEOUT, socket.connect(remote))
        .await
        .map_err(|_| {
            io::Error::new(
                io::ErrorKind::TimedOut,
                "tiempo agotado conectando al destino",
            )
        })?
}

async fn handle_http80<S>(
    mut client: S,
    upstream: &UpstreamProxy,
    counters: &CaptureCounters,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (head, leftover) = timeout(HANDSHAKE_TIMEOUT, read_head(&mut client))
        .await
        .map_err(|_| {
            io::Error::new(
                io::ErrorKind::TimedOut,
                "tiempo agotado leyendo la petición HTTP",
            )
        })??;
    let request_line = first_line(&head);
    let mut parts = request_line.split_whitespace();
    let Some(method) = parts.next() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "petición HTTP sin método",
        ));
    };
    let Some(target) = parts.next() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "petición HTTP sin destino",
        ));
    };
    let version = parts.next().unwrap_or("HTTP/1.1");
    if target.bytes().any(|byte| byte.is_ascii_control()) {
        write_http_error(&mut client, "petición HTTP inválida").await?;
        return Ok(());
    }

    let absolute = if target.starts_with('/') {
        let Some(host) = header_value(&head, b"host") else {
            write_http_error(&mut client, "la petición no incluye Host").await?;
            return Ok(());
        };
        if !is_valid_host_header(&host) {
            write_http_error(&mut client, "la petición incluye un Host inválido").await?;
            return Ok(());
        }
        format!("http://{host}{target}")
    } else if target.starts_with("http://") || target.starts_with("https://") {
        target.to_string()
    } else {
        write_http_error(&mut client, "petición HTTP no soportada").await?;
        return Ok(());
    };
    let head = rewrite_first_line(&head, method, &absolute, version);

    debug!(%absolute, "petición HTTP capturada");
    match upstream.forward_plain(&head).await {
        Ok((mut server, response)) => {
            client.write_all(&response).await?;
            counters
                .bytes_down
                .fetch_add(response.len() as u64, Ordering::Relaxed);
            counters
                .bytes_up
                .fetch_add(head.len() as u64, Ordering::Relaxed);
            if !leftover.is_empty() {
                server.write_all(&leftover).await?;
                counters
                    .bytes_up
                    .fetch_add(leftover.len() as u64, Ordering::Relaxed);
            }
            relay(client, server, counters).await
        }
        Err(error) => {
            warn!(%absolute, %error, "no se pudo reenviar la petición HTTP capturada");
            write_http_error(&mut client, &error.to_string()).await?;
            Ok(())
        }
    }
}

async fn write_http_error<S>(client: &mut S, message: &str) -> io::Result<()>
where
    S: AsyncWrite + Unpin,
{
    let body = format!("{message}\n");
    let response = format!(
        "HTTP/1.1 502 Bad Gateway\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    client.write_all(response.as_bytes()).await?;
    client.shutdown().await
}

fn first_line(head: &[u8]) -> String {
    let line_end = head
        .windows(2)
        .position(|window| window == b"\r\n")
        .unwrap_or(head.len());
    String::from_utf8_lossy(&head[..line_end])
        .trim()
        .to_string()
}

fn header_value(head: &[u8], name: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(head);
    for line in text.split("\r\n").skip(1) {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key
            .trim()
            .eq_ignore_ascii_case(&String::from_utf8_lossy(name))
        {
            let value = value.trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

/// Valida un nombre de host para usarlo como SNI en un `CONNECT`.
fn is_valid_hostname(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with('.')
        && !host.ends_with('.')
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
}

/// Valida la cabecera `Host` (admite puerto e IP literal entre corchetes).
fn is_valid_host_header(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 261
        && host.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_' | b':' | b'[' | b']')
        })
}

fn rewrite_first_line(head: &[u8], method: &str, target: &str, version: &str) -> Vec<u8> {
    let rest = head
        .windows(2)
        .position(|window| window == b"\r\n")
        .map(|position| &head[position + 2..])
        .unwrap_or(&[]);
    let mut rewritten = format!("{method} {target} {version}\r\n").into_bytes();
    rewritten.extend_from_slice(rest);
    rewritten
}

async fn relay<C, S>(client: C, server: S, counters: &CaptureCounters) -> io::Result<()>
where
    C: AsyncRead + AsyncWrite + Unpin,
    S: AsyncRead + AsyncWrite + Unpin,
{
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
                        counters.bytes_up.fetch_add(n as u64, Ordering::Relaxed);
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
                        counters.bytes_down.fetch_add(n as u64, Ordering::Relaxed);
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

async fn udp_loop(
    socket: UdpSocket,
    physical: platform::PhysicalIface,
    mut shutdown: watch::Receiver<bool>,
) {
    use std::collections::HashMap;

    let (mut read_half, mut write_half) = socket.split();
    let (reply_tx, mut reply_rx) = mpsc::unbounded_channel::<(Vec<u8>, SocketAddr, SocketAddr)>();
    let (cleanup_tx, mut cleanup_rx) = mpsc::unbounded_channel::<(SocketAddr, SocketAddr)>();

    let writer = tokio::spawn(async move {
        while let Some((data, source, destination)) = reply_rx.recv().await {
            if write_half.send((data, source, destination)).await.is_err() {
                break;
            }
        }
    });

    let mut flows: HashMap<(SocketAddr, SocketAddr), mpsc::UnboundedSender<Vec<u8>>> =
        HashMap::new();

    loop {
        tokio::select! {
            _ = shutdown.changed() => break,
            key = cleanup_rx.recv() => {
                if let Some(key) = key {
                    flows.remove(&key);
                }
            }
            item = read_half.next() => {
                let Some((payload, local, remote)) = item else { break; };
                // QUIC por UDP/443 se deja caer para que el navegador use TLS
                // sobre TCP y pase por el proxy de la UPR.
                if remote.port() == 443 || !remote.is_ipv4() {
                    continue;
                }
                let key = (local, remote);
                let sender = flows.entry(key).or_insert_with(|| {
                    let (tx, rx) = mpsc::unbounded_channel::<Vec<u8>>();
                    let physical = physical.clone();
                    let reply_tx = reply_tx.clone();
                    let cleanup_tx = cleanup_tx.clone();
                    tokio::spawn(async move {
                        udp_flow(local, remote, rx, reply_tx, physical).await;
                        let _ = cleanup_tx.send((local, remote));
                    });
                    tx
                });
                if sender.send(payload).is_err() {
                    flows.remove(&key);
                }
            }
        }
    }

    writer.abort();
}

async fn udp_flow(
    local: SocketAddr,
    remote: SocketAddr,
    mut payloads: mpsc::UnboundedReceiver<Vec<u8>>,
    replies: mpsc::UnboundedSender<(Vec<u8>, SocketAddr, SocketAddr)>,
    physical: platform::PhysicalIface,
) {
    let Ok(socket) = new_physical_udp_socket(&physical, remote).await else {
        return;
    };
    let mut buffer = vec![0u8; 65_535];
    let idle = tokio::time::sleep(UDP_IDLE_TIMEOUT);
    tokio::pin!(idle);

    loop {
        tokio::select! {
            _ = &mut idle => break,
            item = payloads.recv() => {
                let Some(payload) = item else { break; };
                if socket.send(&payload).await.is_err() {
                    break;
                }
                idle.as_mut().reset(tokio::time::Instant::now() + UDP_IDLE_TIMEOUT);
            }
            received = socket.recv(&mut buffer) => {
                match received {
                    Ok(n) => {
                        if replies.send((buffer[..n].to_vec(), remote, local)).is_err() {
                            break;
                        }
                        idle.as_mut().reset(tokio::time::Instant::now() + UDP_IDLE_TIMEOUT);
                    }
                    Err(_) => break,
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Lado de la interfaz: elevación, IPC y vigilancia del ayudante
// ---------------------------------------------------------------------------

struct ElevatedChild {
    child: Option<Child>,
    stderr: Option<std::process::ChildStderr>,
}

/// Sesión de captura controlada por la interfaz.
pub struct CaptureSession {
    writer: std::net::TcpStream,
    reader_thread: Option<std::thread::JoinHandle<()>>,
    elevated: Option<ElevatedChild>,
    counters: Arc<CaptureCounters>,
    started: Instant,
    alive: Arc<AtomicBool>,
    stopped: std::sync::mpsc::Receiver<()>,
    shutdown_done: bool,
}

impl CaptureSession {
    /// Pide elevación, arranca el ayudante y espera a que el TUN esté listo.
    ///
    /// Devuelve un mensaje claro en español si el usuario cancela los permisos
    /// o si el sistema rechaza la configuración.
    pub fn enable(config: &Config) -> Result<Self, String> {
        let token = random_token()?;
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .map_err(|error| format!("no se pudo abrir el canal con el ayudante: {error}"))?;
        let port = listener
            .local_addr()
            .map_err(|error| format!("no se pudo leer el puerto del canal: {error}"))?
            .port();
        listener
            .set_nonblocking(true)
            .map_err(|error| format!("no se pudo preparar el canal: {error}"))?;

        let exe = std::env::current_exe()
            .map_err(|error| format!("no se pudo localizar el ejecutable: {error}"))?;
        #[cfg(target_os = "windows")]
        {
            let wintun = windows_wintun_path(&exe)?;
            if !wintun.is_file() {
                return Err(format!(
                    "no se encontró wintun.dll junto al ejecutable ({}); reinstala la app o copia el archivo",
                    wintun.display()
                ));
            }
        }
        let mut elevated = spawn_elevated(&exe, port, &token)?;

        let stream = match accept_helper(&listener, &mut elevated) {
            Ok(stream) => stream,
            Err(error) => {
                reap_elevated(elevated);
                return Err(error);
            }
        };
        let _ = stream.set_nonblocking(false);

        let mut writer = match stream.try_clone() {
            Ok(writer) => writer,
            Err(error) => {
                reap_elevated(elevated);
                return Err(format!("no se pudo duplicar el canal: {error}"));
            }
        };
        let mut reader = std::io::BufReader::new(stream);

        let mut token_line = Vec::new();
        let read_token = timeout_read_line(&mut reader, &mut token_line, 5);
        match read_token {
            Ok(0) => {
                let detail = elevation_detail(&mut elevated);
                reap_elevated(elevated);
                return Err(detail);
            }
            Ok(_) => {}
            Err(error) => {
                reap_elevated(elevated);
                return Err(format!("el ayudante no respondió: {error}"));
            }
        }
        if String::from_utf8_lossy(&token_line).trim() != token {
            reap_elevated(elevated);
            return Err("el ayudante de captura no se autenticó".to_string());
        }

        let payload = match serde_json::to_string(config) {
            Ok(payload) => payload,
            Err(error) => {
                let _ = writer.shutdown(std::net::Shutdown::Both);
                reap_elevated(elevated);
                return Err(format!("no se pudo preparar la configuración: {error}"));
            }
        };
        if let Err(error) = writer
            .write_all(format!("{payload}\n").as_bytes())
            .and_then(|()| writer.flush())
        {
            let _ = writer.shutdown(std::net::Shutdown::Both);
            reap_elevated(elevated);
            return Err(format!(
                "no se pudo enviar la configuración al ayudante: {error}"
            ));
        }

        let _ = reader.get_ref().set_read_timeout(Some(SETUP_TIMEOUT));
        let mut event_line = String::new();
        let outcome = loop {
            event_line.clear();
            match reader.read_line(&mut event_line) {
                Ok(0) => {
                    break Err(elevation_detail(&mut elevated));
                }
                Ok(_) => {
                    if let Ok(event) = serde_json::from_str::<HelperEvent>(event_line.trim()) {
                        match event {
                            HelperEvent::Ready { .. } => break Ok(()),
                            HelperEvent::Error { message } => break Err(message),
                            _ => {}
                        }
                    }
                }
                Err(error) => {
                    break Err(
                        if error.kind() == io::ErrorKind::WouldBlock
                            || error.kind() == io::ErrorKind::TimedOut
                        {
                            "tiempo agotado preparando la captura transparente".to_string()
                        } else {
                            format!("se perdió la conexión con el ayudante: {error}")
                        },
                    );
                }
            }
        };
        if let Err(error) = outcome {
            let _ = writer.shutdown(std::net::Shutdown::Both);
            reap_elevated(elevated);
            return Err(error);
        }
        let _ = reader.get_ref().set_read_timeout(None);

        let counters = Arc::new(CaptureCounters::new());
        let alive = Arc::new(AtomicBool::new(true));
        let (stopped_tx, stopped_rx) = std::sync::mpsc::channel();
        let reader_counters = Arc::clone(&counters);
        let reader_alive = Arc::clone(&alive);
        let reader_thread = std::thread::spawn(move || {
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        if let Ok(event) = serde_json::from_str::<HelperEvent>(line.trim()) {
                            match event {
                                HelperEvent::Stats {
                                    connections,
                                    active,
                                    bytes_up,
                                    bytes_down,
                                } => reader_counters.set(connections, active, bytes_up, bytes_down),
                                HelperEvent::Stopped => {
                                    let _ = stopped_tx.send(());
                                    break;
                                }
                                HelperEvent::Error { message } => {
                                    warn!(%message, "error del ayudante de captura");
                                }
                                HelperEvent::Ready { .. } => {}
                            }
                        }
                    }
                }
            }
            let _ = stopped_tx.send(());
            reader_alive.store(false, Ordering::SeqCst);
        });

        Ok(Self {
            writer,
            reader_thread: Some(reader_thread),
            elevated: Some(elevated),
            counters,
            started: Instant::now(),
            alive,
            stopped: stopped_rx,
            shutdown_done: false,
        })
    }

    /// Sigue activo el ayudante y el TUN.
    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// Contadores combinados de la captura.
    pub fn stats(&self) -> ProxyStats {
        ProxyStats {
            connections: self.counters.connections.load(Ordering::Relaxed),
            active: self.counters.active.load(Ordering::Relaxed),
            bytes_up: self.counters.bytes_up.load(Ordering::Relaxed),
            bytes_down: self.counters.bytes_down.load(Ordering::Relaxed),
            uptime: self.started.elapsed(),
        }
    }

    /// Pide al ayudante que limpie las rutas y espere su salida ordenada.
    pub fn disable(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        if self.shutdown_done {
            return;
        }
        self.shutdown_done = true;
        if self.alive.load(Ordering::SeqCst) {
            if let Ok(command) = serde_json::to_string(&HelperCommand::Shutdown) {
                let _ = self.writer.write_all(format!("{command}\n").as_bytes());
                let _ = self.writer.flush();
            }
            let _ = self.stopped.recv_timeout(STOP_TIMEOUT);
        }
        let _ = self.writer.shutdown(std::net::Shutdown::Both);
        if let Some(thread) = self.reader_thread.take() {
            let _ = thread.join();
        }
        if let Some(elevated) = self.elevated.take() {
            reap_elevated(elevated);
        }
    }
}

impl Drop for CaptureSession {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn timeout_read_line(
    reader: &mut std::io::BufReader<std::net::TcpStream>,
    out: &mut Vec<u8>,
    seconds: u64,
) -> Result<usize, io::Error> {
    reader
        .get_ref()
        .set_read_timeout(Some(Duration::from_secs(seconds)))?;
    let mut total = 0;
    let mut byte = [0u8; 1];
    loop {
        let n = reader.read(&mut byte)?;
        if n == 0 {
            break;
        }
        total += n;
        out.push(byte[0]);
        if byte[0] == b'\n' || out.len() > 256 {
            break;
        }
    }
    let _ = reader.get_ref().set_read_timeout(None);
    Ok(total)
}

fn random_token() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|error| format!("no se pudo generar el testigo del canal: {error}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn accept_helper(
    listener: &std::net::TcpListener,
    elevated: &mut ElevatedChild,
) -> Result<std::net::TcpStream, String> {
    let deadline = Instant::now() + ACCEPT_TIMEOUT;
    loop {
        match listener.accept() {
            Ok((stream, _)) => return Ok(stream),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                if let Some(child) = elevated.child.as_mut()
                    && let Ok(Some(_status)) = child.try_wait()
                {
                    if elevated.stderr.is_some() {
                        return Err(elevation_detail(elevated));
                    }
                    return Err("el ayudante de captura terminó antes de conectar".to_string());
                }
                if Instant::now() >= deadline {
                    return Err(
                        "tiempo agotado esperando los permisos de administrador o al ayudante"
                            .to_string(),
                    );
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(error) => return Err(format!("no se pudo aceptar al ayudante: {error}")),
        }
    }
}

fn elevation_detail(elevated: &mut ElevatedChild) -> String {
    if let Some(stderr) = elevated.stderr.as_mut() {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        let lower = text.to_ascii_lowercase();
        if lower.contains("cancel") || lower.contains("-128") || lower.contains("user canceled") {
            return "permisos de administrador cancelados".to_string();
        }
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return format!("no se pudieron obtener permisos de administrador: {trimmed}");
        }
    }
    "no se pudieron obtener permisos de administrador".to_string()
}

fn reap_elevated(elevated: ElevatedChild) {
    let mut elevated = elevated;
    if let Some(mut child) = elevated.child.take() {
        // osascript espera al ayudante; no bloquear la interfaz si tarda.
        let _ = elevated.stderr.take();
        std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                match child.try_wait() {
                    Ok(Some(_)) => return,
                    Ok(None) if Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    _ => break,
                }
            }
            let _ = child.kill();
            let _ = child.wait();
        });
    }
}

#[cfg(target_os = "macos")]
fn spawn_elevated(exe: &std::path::Path, port: u16, token: &str) -> Result<ElevatedChild, String> {
    let command = format!("{} {HELPER_FLAG} {port} {token}", shell_quote(exe));
    let script = format!(
        "do shell script \"{}\" with administrator privileges",
        applescript_escape(&command)
    );
    let mut child = quiet_command("/usr/bin/osascript")
        .arg("-e")
        .arg(script)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("no se pudo pedir permisos de administrador: {error}"))?;
    let stderr = child.stderr.take();
    Ok(ElevatedChild {
        child: Some(child),
        stderr,
    })
}

#[cfg(target_os = "macos")]
fn shell_quote(path: &std::path::Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
}

#[cfg(target_os = "macos")]
fn applescript_escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(target_os = "windows")]
fn windows_wintun_path(exe: &std::path::Path) -> Result<std::path::PathBuf, String> {
    exe.parent()
        .map(|parent| parent.join("wintun.dll"))
        .ok_or_else(|| "no se pudo localizar el directorio del ejecutable".to_string())
}

#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn spawn_elevated(exe: &std::path::Path, port: u16, token: &str) -> Result<ElevatedChild, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
        text.encode_wide().chain(std::iter::once(0)).collect()
    }

    let verb = wide(std::ffi::OsStr::new("runas"));
    let file = wide(exe.as_os_str());
    let parameters = wide(std::ffi::OsStr::new(&format!(
        "{HELPER_FLAG} {port} {token}"
    )));
    // SAFETY: todos los punteros apuntan a cadenas UTF-16 terminadas en NUL
    // que viven durante la llamada; no se conserva ninguno.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            parameters.as_ptr(),
            std::ptr::null(),
            SW_HIDE,
        )
    };
    let code = result as isize;
    if code <= 32 {
        return Err(match code {
            5 | 1223 => "permisos de administrador cancelados".to_string(),
            other => format!("no se pudieron obtener permisos de administrador (código {other})"),
        });
    }
    Ok(ElevatedChild {
        child: None,
        stderr: None,
    })
}

// ---------------------------------------------------------------------------
// Plataforma: creación del TUN, rutas, exclusión y sockets físicos
// ---------------------------------------------------------------------------

fn resolve_bypass_hosts(config: &Config) -> Vec<Ipv4Addr> {
    let mut hosts: Vec<String> = Vec::new();
    let upstream = config.upstream_host.trim();
    if !upstream.is_empty() {
        hosts.push(upstream.to_string());
        if is_upr_proxy_host(upstream) && !hosts.iter().any(|host| host == FALLBACK_HOST) {
            hosts.push(FALLBACK_HOST.to_string());
        }
    }

    let mut addresses = Vec::new();
    for host in hosts {
        if let Ok(ip) = host.parse::<IpAddr>() {
            if let IpAddr::V4(ip) = ip
                && !addresses.contains(&ip)
            {
                addresses.push(ip);
            }
            continue;
        }
        if let Ok(resolved) = (host.as_str(), config.upstream_port).to_socket_addrs() {
            for address in resolved {
                if let IpAddr::V4(ip) = address.ip()
                    && !addresses.contains(&ip)
                {
                    addresses.push(ip);
                }
            }
        }
    }
    addresses
}

fn unique_ipv4(candidates: impl IntoIterator<Item = Ipv4Addr>) -> Vec<Ipv4Addr> {
    let mut result = Vec::new();
    for ip in candidates {
        if !ip.is_loopback() && !result.contains(&ip) {
            result.push(ip);
        }
    }
    result
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;

    const ROUTE: &str = "/sbin/route";
    const SCUTIL: &str = "/usr/sbin/scutil";

    #[derive(Clone)]
    pub(super) struct PhysicalIface {
        pub(super) ifindex: u32,
    }

    pub(super) struct PlatformSetup {
        pub device: tun::AsyncDevice,
        pub physical: PhysicalIface,
        pub cleanup: CleanupGuard,
        pub tun_name: String,
    }

    pub(super) fn setup(config: &Config) -> Result<PlatformSetup, String> {
        let default_route = quiet_command(ROUTE)
            .args(["-n", "get", "default"])
            .output()
            .map_err(|error| format!("no se pudo consultar la ruta por defecto: {error}"))?;
        let text = String::from_utf8_lossy(&default_route.stdout);
        let (gateway, interface) = parse_default_route(&text)
            .ok_or_else(|| "no se encontró una ruta por defecto IPv4 utilizable".to_string())?;
        let ifindex = interface_index(&interface)
            .ok_or_else(|| format!("no se pudo resolver la interfaz {interface}"))?;

        let bypass_hosts = resolve_bypass_hosts(config);
        let dns_servers = macos_dns_servers();

        let mut tun_config = Configuration::default();
        tun_config
            .address(TUN_ADDRESS)
            .destination(TUN_GATEWAY)
            .netmask(TUN_NETMASK)
            .mtu(TUN_MTU)
            .up();
        let device = tun::create_as_async(&tun_config).map_err(|error| {
            format!(
                "no se pudo crear el túnel TUN (se necesitan permisos de administrador): {error}"
            )
        })?;
        let tun_name = device.tun_name().unwrap_or_else(|_| "utun".to_string());

        let gateway_text = gateway.to_string();
        let tun_gateway_text = TUN_GATEWAY.to_string();
        let mut routes: Vec<WatchdogCommand> = Vec::new();
        let result = (|| -> Result<(), String> {
            for network in BYPASS_NETWORKS {
                add_route(&mut routes, &["-net", network, &gateway_text], false)?;
            }
            for server in &dns_servers {
                add_route(
                    &mut routes,
                    &["-host", &server.to_string(), &gateway_text],
                    false,
                )?;
            }
            for host in &bypass_hosts {
                add_route(
                    &mut routes,
                    &["-host", &host.to_string(), &gateway_text],
                    false,
                )?;
            }
            add_route(&mut routes, &["-net", "0.0.0.0/1", &tun_gateway_text], true)?;
            add_route(
                &mut routes,
                &["-net", "128.0.0.0/1", &tun_gateway_text],
                true,
            )?;
            Ok(())
        })();
        if let Err(error) = result {
            run_cleanup_commands(&routes);
            return Err(error);
        }
        // `tun` crea la ruta conectada 10.10.10.0/24 por 10.10.10.1. Va al
        // principio de la lista porque la limpieza recorre en orden inverso y
        // debe borrarse al final, cuando el resto ya no envía tráfico al TUN.
        routes.insert(
            0,
            WatchdogCommand {
                program: ROUTE.to_string(),
                args: vec![
                    "-n".to_string(),
                    "delete".to_string(),
                    "-net".to_string(),
                    TUN_SUBNET.to_string(),
                    tun_gateway_text,
                ],
            },
        );

        let mut cleanup = CleanupGuard::new(routes);
        if let Err(error) = cleanup.arm() {
            cleanup.run();
            return Err(error);
        }

        Ok(PlatformSetup {
            device,
            physical: PhysicalIface { ifindex },
            cleanup,
            tun_name,
        })
    }

    fn add_route(
        routes: &mut Vec<WatchdogCommand>,
        args: &[&str],
        mandatory: bool,
    ) -> Result<(), String> {
        let output = quiet_command(ROUTE)
            .arg("-n")
            .arg("add")
            .args(args)
            .output()
            .map_err(|error| format!("no se pudo ejecutar route: {error}"))?;
        if output.status.success() {
            let mut delete_args = vec!["-n".to_string(), "delete".to_string()];
            delete_args.extend(args.iter().map(|value| value.to_string()));
            routes.push(WatchdogCommand {
                program: ROUTE.to_string(),
                args: delete_args,
            });
            Ok(())
        } else if mandatory {
            Err(format!(
                "el sistema rechazó la ruta {}: {}",
                args.join(" "),
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        } else {
            // Una ruta existente ya excluye ese destino del TUN.
            Ok(())
        }
    }

    fn interface_index(name: &str) -> Option<u32> {
        let name = std::ffi::CString::new(name).ok()?;
        // SAFETY: el nombre es un CString válido durante la llamada.
        #[allow(unsafe_code)]
        let index = unsafe { libc::if_nametoindex(name.as_ptr()) };
        (index != 0).then_some(index)
    }

    fn macos_dns_servers() -> Vec<Ipv4Addr> {
        let mut servers = Vec::new();
        if let Ok(output) = quiet_command(SCUTIL).args(["--dns"]).output() {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                let line = line.trim();
                if let Some(rest) = line.strip_prefix("nameserver[")
                    && let Some((_, value)) = rest.split_once(':')
                    && let Ok(ip) = value.trim().parse::<Ipv4Addr>()
                {
                    servers.push(ip);
                }
            }
        }
        if servers.is_empty()
            && let Ok(text) = std::fs::read_to_string("/etc/resolv.conf")
        {
            for line in text.lines() {
                let mut parts = line.split_whitespace();
                if parts.next() == Some("nameserver")
                    && let Some(value) = parts.next()
                    && let Ok(ip) = value.parse::<Ipv4Addr>()
                {
                    servers.push(ip);
                }
            }
        }
        unique_ipv4(servers)
    }

    fn parse_default_route(text: &str) -> Option<(Ipv4Addr, String)> {
        let mut gateway = None;
        let mut interface = None;
        for line in text.lines() {
            let line = line.trim();
            if let Some(value) = line.strip_prefix("gateway:") {
                gateway = value.trim().parse::<Ipv4Addr>().ok();
            } else if let Some(value) = line.strip_prefix("interface:") {
                let value = value.trim();
                if !value.is_empty() {
                    interface = Some(value.to_string());
                }
            }
        }
        Some((gateway?, interface?))
    }

    pub(super) fn bind_interface(socket: &socket2::Socket, ifindex: u32) -> io::Result<()> {
        use std::os::fd::AsRawFd;
        let value = ifindex;
        // SAFETY: el descriptor es válido y `value` apunta a un u32 del tamaño
        // indicado durante la llamada.
        #[allow(unsafe_code)]
        let rc = unsafe {
            libc::setsockopt(
                socket.as_raw_fd(),
                libc::IPPROTO_IP,
                libc::IP_BOUND_IF,
                (&value as *const u32).cast(),
                std::mem::size_of::<u32>() as libc::socklen_t,
            )
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn parses_default_route() {
            let text = "route to: default\ndestination: default\ngateway: 192.168.1.1\ninterface: en0\nflags: <UP,GATEWAY,DONE,STATIC,PRCLONING,GLOBAL>\n";
            assert_eq!(
                parse_default_route(text),
                Some((Ipv4Addr::new(192, 168, 1, 1), "en0".to_string()))
            );
            assert_eq!(parse_default_route("gateway: link#4\ninterface: en1"), None);
        }
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;

    #[derive(Clone)]
    pub(super) struct PhysicalIface {
        pub(super) ifindex: u32,
    }

    pub(super) struct PlatformSetup {
        pub device: tun::AsyncDevice,
        pub physical: PhysicalIface,
        pub cleanup: CleanupGuard,
        pub tun_name: String,
    }

    pub(super) fn setup(config: &Config) -> Result<PlatformSetup, String> {
        let (gateway, physical_ifindex) = windows_default_route()?;
        let bypass_hosts = resolve_bypass_hosts(config);
        let dns_servers = windows_dns_servers();

        let mut tun_config = Configuration::default();
        tun_config
            .tun_name("UPR Proxy")
            .address(TUN_ADDRESS)
            .netmask(TUN_NETMASK)
            .mtu(TUN_MTU)
            .layer(Layer::L3)
            .up();
        let exe = std::env::current_exe()
            .map_err(|error| format!("no se pudo localizar el ejecutable: {error}"))?;
        let wintun = windows_wintun_path(&exe)?;
        if !wintun.is_file() {
            return Err(format!(
                "no se encontró wintun.dll junto al ejecutable ({}); reinstala la app o copia el archivo",
                wintun.display()
            ));
        }
        tun_config.platform_config(|platform| {
            // Ruta absoluta: evita que `tun` busque `wintun.dll` en el
            // directorio de trabajo actual, que no es confiable con permisos
            // de administrador.
            platform.wintun_file(wintun.clone().into_os_string());
            platform.wait_for_interfaces(true, false, Duration::from_secs(10));
        });
        let device = tun::create_as_async(&tun_config).map_err(|error| {
            format!(
                "no se pudo crear el túnel TUN (revisa que wintun.dll esté junto al ejecutable y que haya permisos de administrador): {error}"
            )
        })?;
        let tun_name = device
            .tun_name()
            .unwrap_or_else(|_| "UPR Proxy".to_string());
        let tun_index = device
            .tun_index()
            .map_err(|error| format!("no se pudo leer el índice del adaptador TUN: {error}"))?
            as u32;

        let gateway_text = gateway.to_string();
        let tun_gateway_text = TUN_GATEWAY.to_string();
        let tun_index_text = tun_index.to_string();
        let physical_if_text = physical_ifindex.to_string();
        let mut routes: Vec<WatchdogCommand> = Vec::new();
        let result = (|| -> Result<(), String> {
            for network in BYPASS_NETWORKS {
                let Some((address, mask)) = ipv4_cidr(network) else {
                    continue;
                };
                add_route(
                    &mut routes,
                    &[&address, &mask, &gateway_text, &physical_if_text],
                    false,
                )?;
            }
            for server in &dns_servers {
                add_route(
                    &mut routes,
                    &[
                        &server.to_string(),
                        "255.255.255.255",
                        &gateway_text,
                        &physical_if_text,
                    ],
                    false,
                )?;
            }
            for host in &bypass_hosts {
                add_route(
                    &mut routes,
                    &[
                        &host.to_string(),
                        "255.255.255.255",
                        &gateway_text,
                        &physical_if_text,
                    ],
                    false,
                )?;
            }
            add_route(
                &mut routes,
                &["0.0.0.0", "128.0.0.0", &tun_gateway_text, &tun_index_text],
                true,
            )?;
            add_route(
                &mut routes,
                &["128.0.0.0", "128.0.0.0", &tun_gateway_text, &tun_index_text],
                true,
            )?;
            Ok(())
        })();
        if let Err(error) = result {
            run_cleanup_commands(&routes);
            return Err(error);
        }

        let mut cleanup = CleanupGuard::new(routes);
        if let Err(error) = cleanup.arm() {
            cleanup.run();
            return Err(error);
        }

        Ok(PlatformSetup {
            device,
            physical: PhysicalIface {
                ifindex: physical_ifindex,
            },
            cleanup,
            tun_name,
        })
    }

    fn add_route(
        routes: &mut Vec<WatchdogCommand>,
        parts: &[&str],
        mandatory: bool,
    ) -> Result<(), String> {
        let [destination, mask, gateway, interface] = parts else {
            return Err("argumentos de ruta inválidos".to_string());
        };
        let output = quiet_command("route")
            .args([
                "add",
                destination,
                "mask",
                mask,
                gateway,
                "metric",
                "1",
                "if",
                interface,
            ])
            .output()
            .map_err(|error| format!("no se pudo ejecutar route: {error}"))?;
        if output.status.success() {
            routes.push(WatchdogCommand {
                program: "route".to_string(),
                args: vec![
                    "delete".to_string(),
                    destination.to_string(),
                    "mask".to_string(),
                    mask.to_string(),
                    gateway.to_string(),
                    "if".to_string(),
                    interface.to_string(),
                ],
            });
            Ok(())
        } else if mandatory {
            Err(format!(
                "el sistema rechazó la ruta {destination}/{mask}: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        } else {
            Ok(())
        }
    }

    fn powershell(script: &str) -> Option<String> {
        let output = quiet_command("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).to_string())
    }

    fn windows_default_route() -> Result<(Ipv4Addr, u32), String> {
        let script = "Get-NetRoute -AddressFamily IPv4 -DestinationPrefix '0.0.0.0/0' | Where-Object { $_.NextHop -ne '0.0.0.0' } | Sort-Object RouteMetric | ForEach-Object { \"$($_.NextHop) $($_.ifIndex)\" }";
        let output = powershell(script)
            .ok_or_else(|| "no se pudo consultar la ruta por defecto de Windows".to_string())?;
        parse_windows_default(&output)
            .ok_or_else(|| "no se encontró una ruta por defecto IPv4 utilizable".to_string())
    }

    fn windows_dns_servers() -> Vec<Ipv4Addr> {
        let mut servers = Vec::new();
        if let Some(output) =
            powershell("(Get-DnsClientServerAddress -AddressFamily IPv4).ServerAddresses")
        {
            for line in output.lines() {
                if let Ok(ip) = line.trim().parse::<Ipv4Addr>() {
                    servers.push(ip);
                }
            }
        }
        if servers.is_empty()
            && let Ok(output) = quiet_command("ipconfig").arg("/all").output()
        {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                if !line.to_ascii_uppercase().contains("DNS") {
                    continue;
                }
                let Some((_, rest)) = line.rsplit_once(':') else {
                    continue;
                };
                for token in rest.split_whitespace() {
                    if let Ok(ip) = token.parse::<Ipv4Addr>() {
                        servers.push(ip);
                    }
                }
            }
        }
        unique_ipv4(servers)
    }

    fn parse_windows_default(text: &str) -> Option<(Ipv4Addr, u32)> {
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            let Some(next_hop) = parts.next() else {
                continue;
            };
            let Some(index) = parts.next() else {
                continue;
            };
            let Ok(next_hop) = next_hop.parse::<Ipv4Addr>() else {
                continue;
            };
            let Ok(index) = index.parse::<u32>() else {
                continue;
            };
            if index != 0 && !next_hop.is_unspecified() && !next_hop.is_loopback() {
                return Some((next_hop, index));
            }
        }
        None
    }

    fn ipv4_cidr(cidr: &str) -> Option<(String, String)> {
        let (address, prefix) = cidr.split_once('/')?;
        let address: Ipv4Addr = address.parse().ok()?;
        let prefix: u32 = prefix.parse().ok()?;
        if prefix > 32 {
            return None;
        }
        let bits = u32::from(address);
        let mask = if prefix == 0 {
            0
        } else {
            u32::MAX << (32 - prefix)
        };
        let network = Ipv4Addr::from(bits & mask);
        let mask = Ipv4Addr::from(mask);
        Some((network.to_string(), mask.to_string()))
    }

    pub(super) fn bind_interface(socket: &socket2::Socket, ifindex: u32) -> io::Result<()> {
        use std::os::windows::io::AsRawSocket;
        const IP_UNICAST_IF: i32 = 31;
        let value = ifindex.to_be();
        // SAFETY: el socket es válido y `value` apunta a un u32 del tamaño
        // indicado durante la llamada.
        #[allow(unsafe_code)]
        let rc = unsafe {
            windows_sys::Win32::Networking::WinSock::setsockopt(
                socket.as_raw_socket() as usize,
                windows_sys::Win32::Networking::WinSock::IPPROTO_IP,
                IP_UNICAST_IF,
                (&value as *const u32).cast(),
                std::mem::size_of::<u32>() as i32,
            )
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn parses_windows_default_route() {
            let output = "192.168.1.1 12\n10.0.0.1 7\n";
            assert_eq!(
                parse_windows_default(output),
                Some((Ipv4Addr::new(192, 168, 1, 1), 12))
            );
            assert_eq!(parse_windows_default("no hay rutas\n"), None);
        }

        #[test]
        fn converts_cidr_to_network_and_mask() {
            assert_eq!(
                ipv4_cidr("10.0.0.0/8"),
                Some(("10.0.0.0".to_string(), "255.0.0.0".to_string()))
            );
            assert_eq!(
                ipv4_cidr("172.16.0.0/12"),
                Some(("172.16.0.0".to_string(), "255.240.0.0".to_string()))
            );
            assert_eq!(
                ipv4_cidr("192.168.0.0/16"),
                Some(("192.168.0.0".to_string(), "255.255.0.0".to_string()))
            );
            assert_eq!(ipv4_cidr("bad"), None);
        }
    }
}

fn new_physical_tcp_socket(
    physical: &platform::PhysicalIface,
) -> io::Result<tokio::net::TcpSocket> {
    let socket = socket2::Socket::new(
        socket2::Domain::IPV4,
        socket2::Type::STREAM,
        Some(socket2::Protocol::TCP),
    )?;
    socket.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)).into())?;
    platform::bind_interface(&socket, physical.ifindex)?;
    socket.set_nonblocking(true)?;
    let stream: std::net::TcpStream = socket.into();
    Ok(tokio::net::TcpSocket::from_std_stream(stream))
}

async fn new_physical_udp_socket(
    physical: &platform::PhysicalIface,
    remote: SocketAddr,
) -> io::Result<tokio::net::UdpSocket> {
    let socket = socket2::Socket::new(
        socket2::Domain::IPV4,
        socket2::Type::DGRAM,
        Some(socket2::Protocol::UDP),
    )?;
    socket.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)).into())?;
    platform::bind_interface(&socket, physical.ifindex)?;
    socket.set_nonblocking(true)?;
    let socket: std::net::UdpSocket = socket.into();
    socket.connect(remote)?;
    tokio::net::UdpSocket::from_std(socket)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_request_line_with_absolute_uri() {
        let head = b"GET /ruta HTTP/1.1\r\nHost: ejemplo.com\r\n\r\n";
        let rewritten = rewrite_first_line(head, "GET", "http://ejemplo.com/ruta", "HTTP/1.1");
        assert_eq!(
            rewritten,
            b"GET http://ejemplo.com/ruta HTTP/1.1\r\nHost: ejemplo.com\r\n\r\n"
        );
    }

    #[test]
    fn finds_host_header_case_insensitively() {
        let head = b"GET / HTTP/1.1\r\nHost: Ejemplo.COM:8080\r\n\r\n";
        assert_eq!(
            header_value(head, b"host").as_deref(),
            Some("Ejemplo.COM:8080")
        );
    }

    #[test]
    fn unique_ipv4_drops_loopback_and_duplicates() {
        let values = unique_ipv4([
            Ipv4Addr::new(127, 0, 0, 1),
            Ipv4Addr::new(10, 2, 1, 80),
            Ipv4Addr::new(10, 2, 1, 80),
            Ipv4Addr::new(8, 8, 8, 8),
        ]);
        assert_eq!(
            values,
            vec![Ipv4Addr::new(10, 2, 1, 80), Ipv4Addr::new(8, 8, 8, 8)]
        );
    }

    #[test]
    fn random_tokens_are_hex_and_distinct() {
        let first = random_token().unwrap();
        let second = random_token().unwrap();
        assert_eq!(first.len(), 32);
        assert!(first.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_ne!(first, second);
    }

    #[test]
    fn validates_sni_hostnames_and_host_headers() {
        assert!(is_valid_hostname("example.com"));
        assert!(is_valid_hostname("sub-1.example.co.uk"));
        assert!(!is_valid_hostname(""));
        assert!(!is_valid_hostname("example.com:443"));
        assert!(!is_valid_hostname("example.com\r\nX: y"));
        assert!(!is_valid_hostname(".example.com"));
        assert!(!is_valid_hostname("example.com."));
        assert!(is_valid_host_header("Example.COM:8080"));
        assert!(is_valid_host_header("[::1]:8080"));
        assert!(!is_valid_host_header("example.com/ruta"));
        assert!(!is_valid_host_header("example.com X"));
    }

    #[test]
    fn helper_events_roundtrip() {
        let event = HelperEvent::Stats {
            connections: 3,
            active: 1,
            bytes_up: 10,
            bytes_down: 20,
        };
        let encoded = serde_json::to_string(&event).unwrap();
        assert!(encoded.contains("\"type\":\"stats\""));
        let decoded: HelperEvent = serde_json::from_str(&encoded).unwrap();
        assert!(matches!(decoded, HelperEvent::Stats { connections: 3, .. }));
    }
}

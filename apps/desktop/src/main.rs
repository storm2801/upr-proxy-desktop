// En Windows la app es gráfica: sin este atributo se abre además una consola.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(debug_assertions)]
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use eframe::egui::{self, ViewportCommand};
use upr_proxy_core::{
    Config, Credentials, DEFAULT_LISTEN_PORT, PortalOutcome, Prefs, ProbeResult, ProbeStatus,
    ProxyServer, ProxyStats, RunningServer, autostart, creds, network, portal, probe, sysproxy,
    transparent,
};

mod icon;
mod logging;
mod theme;
mod tray;
mod widgets;

use theme::{
    AMBER, AMBER_BORDER, AMBER_DARK, AMBER_SOFT, BG, BORDER, Breakpoint, GRAY, GRAY_LIGHT, GREEN,
    GREEN_BORDER, GREEN_BRIGHT, GREEN_DARK, GREEN_MINT, GREEN_SOFT, HERO_OVERLAP, MAX_CONTENT,
    PLATFORM, RED, RED_BORDER, RED_SOFT, SURFACE_SOFT, TEXT, WHITE, bold, medium, semibold,
};
use tray::TrayAction;
use widgets::{
    Icon, PrimaryTone, card, card_header, chip, divider, field_label, locked_note, metric_tile,
    paint_hero, primary_button, soft_button, soft_button_icon, status_dot, text_input, toggle_row,
};

const INTRANET_URL: &str = "http://intranet.upr.edu.cu/";

const HELP: &str = "\
UPR Proxy Desktop

Uso: upr-proxy-desktop [opciones]

Opciones:
  -h, --help       Muestra esta ayuda y sale
  -V, --version    Muestra la versión y sale
      --hidden     Arranca oculto en la bandeja y con el proxy ya conectado

Variables de entorno:
  UPR_PROXY_HIDDEN=1       Equivale a --hidden
  UPR_PROXY_LOG=debug      Nivel de registro (error, warn, info, debug, trace)
";

/// Estado que se muestra en la cabecera y en la tarjeta de estado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Idle,
    Busy,
    Running,
    /// El proxy local funciona, pero algo del sistema falló (por ejemplo, el
    /// proxy del SO no se pudo cambiar).
    Warning,
    Error,
}

impl Tone {
    fn title(self) -> &'static str {
        match self {
            Tone::Idle => "Desconectado",
            Tone::Busy => "Conectando…",
            Tone::Running => "Conectado",
            Tone::Warning => "Activo con avisos",
            Tone::Error => "Sin conexión",
        }
    }

    /// Variante corta para ventanas estrechas.
    fn short_title(self) -> &'static str {
        match self {
            Tone::Idle => "Inactivo",
            Tone::Busy => "Conectando",
            Tone::Running => "Conectado",
            Tone::Warning => "Avisos",
            Tone::Error => "Error",
        }
    }

    /// Color del punto en la tarjeta de estado.
    fn dot(self) -> egui::Color32 {
        match self {
            Tone::Idle => GRAY,
            Tone::Busy | Tone::Warning => AMBER,
            Tone::Running => GREEN_BRIGHT,
            Tone::Error => RED,
        }
    }

    /// Color del punto sobre la cabecera oscura.
    fn hero_dot(self) -> egui::Color32 {
        match self {
            Tone::Idle => egui::Color32::from_rgb(0xBE, 0xD3, 0xC6),
            Tone::Busy => egui::Color32::from_rgb(0xFF, 0xD0, 0x7A),
            Tone::Running => egui::Color32::from_rgb(0x86, 0xE5, 0xA9),
            Tone::Warning => egui::Color32::from_rgb(0xFF, 0xC4, 0x6E),
            Tone::Error => egui::Color32::from_rgb(0xFF, 0x9E, 0x8F),
        }
    }

    /// Color del título grande de la tarjeta de estado.
    fn text(self) -> egui::Color32 {
        match self {
            Tone::Idle => TEXT,
            Tone::Busy | Tone::Warning => AMBER_DARK,
            Tone::Running => GREEN_DARK,
            Tone::Error => RED,
        }
    }

    /// Fondo del panel de estado.
    fn soft_bg(self) -> egui::Color32 {
        match self {
            Tone::Idle => SURFACE_SOFT,
            Tone::Busy | Tone::Warning => AMBER_SOFT,
            Tone::Running => GREEN_SOFT,
            Tone::Error => RED_SOFT,
        }
    }

    /// Borde del panel de estado.
    fn soft_border(self) -> egui::Color32 {
        match self {
            Tone::Idle => BORDER,
            Tone::Busy | Tone::Warning => AMBER_BORDER,
            Tone::Running => GREEN_BORDER,
            Tone::Error => RED_BORDER,
        }
    }
}

/// El proxy del sistema queda marcado aquí mientras está activo, para poder
/// restaurarlo si la app se cierra de golpe o con una señal.
static SYSTEM_PROXY_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Recuerda si el proxy del sistema quedó puesto por nosotros.
fn set_system_proxy_active(active: bool) {
    SYSTEM_PROXY_ACTIVE.store(active, Ordering::SeqCst);
}

/// Restaura el proxy del sistema si todavía estaba activo.
fn restore_system_proxy() {
    if SYSTEM_PROXY_ACTIVE.swap(false, Ordering::SeqCst) {
        let _ = sysproxy::disable();
    }
}

/// Opciones de la línea de comandos. La app solo tiene tres, así que se leen a
/// mano en vez de arrastrar un analizador completo.
#[derive(Debug, Clone, Copy, Default)]
struct Args {
    hidden: bool,
    help: bool,
    version: bool,
}

impl Args {
    fn parse() -> Self {
        let mut args = Self::default();

        for argument in std::env::args().skip(1) {
            match argument.as_str() {
                "-h" | "--help" => args.help = true,
                "-V" | "--version" => args.version = true,
                "--hidden" => args.hidden = true,
                other => eprintln!("Opción desconocida: {other}. Usa --help."),
            }
        }

        if std::env::var_os("UPR_PROXY_HIDDEN").is_some_and(|value| value == "1") {
            args.hidden = true;
        }

        args
    }
}

fn main() -> eframe::Result {
    let args = Args::parse();

    if args.help {
        print!("{HELP}");
        return Ok(());
    }
    if args.version {
        println!("UPR Proxy Desktop {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    logging::init();
    install_panic_hook();

    #[allow(unused_mut)]
    let mut inner_size = egui::vec2(1040.0, 820.0);

    // Solo en depuración: permite capturar la ventana a otros tamaños.
    #[cfg(debug_assertions)]
    if let Some(size) = debug_window_size() {
        inner_size = size;
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(inner_size)
            .with_min_inner_size([460.0, 620.0])
            .with_icon(icon::window_icon())
            .with_visible(!args.hidden)
            .with_title(format!("UPR Proxy {}", env!("CARGO_PKG_VERSION"))),
        ..Default::default()
    };

    eframe::run_native(
        "UPR Proxy",
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, args)))),
    )
}

/// Copia texto al portapapeles.
///
/// En Wayland, el `arboard` de egui escribe en el portapapeles de X11 aunque la
/// sesión sea Wayland, así que otras apps no ven nada. `wl-copy` publica el
/// texto en el portapapeles del compositor cuando hay una sesión Wayland.
fn copy_to_clipboard(ctx: &egui::Context, text: String) {
    ctx.copy_text(text.clone());

    #[cfg(target_os = "linux")]
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        copy_to_wayland_clipboard(&text);
    }
}

#[cfg(target_os = "linux")]
fn copy_to_wayland_clipboard(text: &str) {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let Ok(mut child) = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        tracing::warn!("wl-copy no está disponible; el portapapeles Wayland no se actualizó");
        return;
    };

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(text.as_bytes());
    }
    let _ = child.wait();
}

/// Si la app se cierra de golpe, el proxy del sistema no puede quedarse puesto:
/// dejaría al equipo sin red. El enganche de pánico lo restaura.
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_system_proxy();
        transparent::cleanup_sync();
        previous(info);
    }));
}

/// Espera `Ctrl-C` o `SIGTERM` en segundo plano y avisa a la interfaz.
///
/// Así el cierre por señal también restaura el proxy del sistema, en vez de
/// dejar el equipo apuntando a un proxy que ya no existe.
fn watch_signals(runtime: &tokio::runtime::Runtime, tx: Sender<Message>) {
    runtime.spawn(async move {
        wait_for_shutdown_signal().await;
        let _ = tx.send(Message::Signal);
    });
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};

        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = terminate.recv() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }

    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

#[cfg(debug_assertions)]
fn debug_window_size() -> Option<egui::Vec2> {
    let raw = std::env::var("UPR_PROXY_SIZE").ok()?;
    let (width, height) = raw.split_once('x')?;
    Some(egui::vec2(
        width.trim().parse().ok()?,
        height.trim().parse().ok()?,
    ))
}

enum Message {
    /// Resultado del preflight antes de activar el proxy local.
    Preflight(Result<Config, String>),
    Probe(ProbeResult),
    Portal(PortalOutcome),
    Saved(Result<(), String>),
    /// El sistema pidió cerrar: Ctrl-C o SIGTERM.
    Signal,
}

struct App {
    runtime: tokio::runtime::Runtime,
    tx: Sender<Message>,
    rx: Receiver<Message>,
    user: String,
    password: String,
    show_password: bool,
    upstream_host: String,
    upstream_port: String,
    server: Option<RunningServer>,
    transparent: Option<transparent::TransparentProxy>,
    stats: ProxyStats,
    use_system_proxy: bool,
    transparent_proxy: bool,
    portal_on_start: bool,
    system_proxy_on: bool,
    busy: Option<&'static str>,
    status: String,
    status_is_error: bool,
    /// Momento del último «copiado» de la dirección local, para el aviso breve.
    copied_at: Option<std::time::Instant>,
    /// Visor de registro abierto.
    show_logs: bool,
    /// Momento del último «copiado» del registro, para el aviso breve.
    log_copied_at: Option<std::time::Instant>,
    logo: egui::TextureHandle,
    tray: Option<tray::Tray>,
    tray_ready: bool,
    autostart: bool,
    close_to_tray: bool,
    quitting: bool,
    pending_quit: bool,
    started_hidden: bool,
    #[cfg(debug_assertions)]
    screenshot_path: Option<PathBuf>,
    #[cfg(debug_assertions)]
    screenshot_start: std::time::Instant,
    #[cfg(debug_assertions)]
    screenshot_taken: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, args: Args) -> Self {
        theme::install(&cc.egui_ctx);

        let (rgba, width, height) = icon::logo_rgba();
        let logo = cc.egui_ctx.load_texture(
            "logo-upr",
            egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &rgba),
            egui::TextureOptions::LINEAR,
        );

        let (tx, rx) = mpsc::channel();
        let (user, password) = match creds::load() {
            Ok(Some(saved)) => (saved.username, saved.password),
            Ok(None) => (String::new(), String::new()),
            Err(error) => {
                eprintln!("No se pudieron leer las credenciales guardadas: {error}");
                (String::new(), String::new())
            }
        };

        let prefs = Prefs::load();
        tracing::info!(ruta = ?Prefs::path(), "preferencias cargadas");
        tracing::info!(
            version = env!("CARGO_PKG_VERSION"),
            plataforma = PLATFORM,
            "aplicación iniciada"
        );

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("no se pudo crear el runtime de tokio");

        watch_signals(&runtime, tx.clone());

        let app = Self {
            runtime,
            tx,
            rx,
            user,
            password,
            show_password: false,
            upstream_host: prefs.upstream_host,
            upstream_port: prefs.upstream_port.to_string(),
            server: None,
            transparent: None,
            stats: ProxyStats::default(),
            use_system_proxy: prefs.use_system_proxy,
            transparent_proxy: prefs.transparent_proxy,
            portal_on_start: prefs.portal_on_start,
            system_proxy_on: false,
            busy: None,
            status: "Pulsa Conectar para empezar.".to_string(),
            status_is_error: false,
            copied_at: None,
            show_logs: false,
            log_copied_at: None,
            logo,
            tray: None,
            tray_ready: false,
            autostart: autostart::is_enabled().unwrap_or(false),
            close_to_tray: prefs.close_to_tray,
            quitting: false,
            pending_quit: false,
            started_hidden: args.hidden,
            #[cfg(debug_assertions)]
            screenshot_path: std::env::var_os("UPR_PROXY_SCREENSHOT").map(PathBuf::from),
            #[cfg(debug_assertions)]
            screenshot_start: std::time::Instant::now(),
            #[cfg(debug_assertions)]
            screenshot_taken: false,
        };

        // Atajo de depuración para capturas: arranca contra un upstream local
        // sin tocar el proxy del sistema.
        #[cfg(debug_assertions)]
        let app = {
            let mut app = app;
            if std::env::var_os("UPR_PROXY_AUTOSTART").is_some() {
                app.use_system_proxy = false;
                app.upstream_host = "127.0.0.1".to_string();
                app.upstream_port = "18080".to_string();
                app.user = "alumno".to_string();
                app.password = "s3cr3t".to_string();
                app.start();
            }
            if std::env::var_os("UPR_PROXY_SHOW_LOGS").is_some() {
                app.show_logs = true;
            }
            app
        };

        // El arranque automático deja la app en la bandeja con el proxy ya en
        // marcha: para eso se configura, no para abrir una ventana al entrar.
        let mut app = app;
        if args.hidden {
            app.start();
        }
        app
    }

    fn config(&self) -> Result<Config, String> {
        let upstream_port = self
            .upstream_port
            .trim()
            .parse::<u16>()
            .map_err(|_| "El puerto del proxy UPR no es válido.".to_string())?;

        let upstream_host = self.upstream_host.trim();
        if upstream_host.is_empty() {
            return Err("Falta el host del proxy UPR.".to_string());
        }

        let credentials = if self.user.trim().is_empty() || self.password.is_empty() {
            None
        } else {
            Some(Credentials::new(self.user.trim(), self.password.clone()))
        };

        Ok(Config {
            listen: (std::net::Ipv4Addr::LOCALHOST, DEFAULT_LISTEN_PORT).into(),
            upstream_host: upstream_host.to_string(),
            upstream_port,
            credentials,
        })
    }

    fn start(&mut self) {
        let config = match self.config() {
            Ok(config) => config,
            Err(message) => return self.fail(message),
        };

        // Igual que la app móvil: primero se verifica el proxy con las
        // credenciales reales. Un 407 nunca debe dejar el proxy local activo
        // ni mostrar el estado como conectado.
        if config.credentials.is_none() {
            return self.fail("Faltan el usuario o la contraseña.".to_string());
        }

        let tx = self.tx.clone();
        let try_portal = self.portal_on_start;
        let on_upr = match network::is_on_upr_network() {
            Ok(value) => value,
            Err(error) => {
                tracing::warn!(%error, "no se pudieron leer las interfaces de red");
                false
            }
        };
        self.busy = Some("Verificando el proxy…");
        self.status = "Comprobando el proxy de la UPR…".to_string();
        self.status_is_error = false;

        tracing::info!(
            upstream = %format!("{}:{}", config.upstream_host, config.upstream_port),
            local = %config.listen,
            portal_al_conectar = try_portal,
            red_upr = on_upr,
            "solicitud de conexión"
        );

        self.runtime.spawn(async move {
            // Con el portal activo en la red de la UPR conviene no esperar
            // demasiado: si el proxy no contesta pronto, el portal decide.
            let probe_timeout = if try_portal && on_upr {
                Duration::from_secs(3)
            } else {
                probe::PROBE_TIMEOUT
            };
            let first = probe::check_with(
                &config.upstream_host,
                config.upstream_port,
                config.credentials.as_ref(),
                probe_timeout,
            )
            .await;
            tracing::info!(
                estado = ?first.status,
                mensaje = %first.message,
                "resultado de la prueba del proxy"
            );

            let result = match first.status {
                ProbeStatus::Ok => Ok(config),
                ProbeStatus::AuthFailed => Err(first.message),
                _ if try_portal && on_upr => {
                    tracing::info!("el proxy no respondió; intentando iniciar sesión en el portal");
                    let outcome = portal::authenticate(&config, Duration::from_secs(15)).await;
                    if outcome.ok {
                        Ok(config)
                    } else {
                        Err(outcome.message)
                    }
                }
                _ => {
                    let mut message = first.message;
                    if !on_upr && first.status == ProbeStatus::Unreachable {
                        message.push_str(
                            " Comprueba que estás conectado a la red de la UPR (10.2.x.x).",
                        );
                    }
                    Err(message)
                }
            };
            let _ = tx.send(Message::Preflight(result));
        });
    }

    fn start_server(&mut self, config: Config) {
        let proxy = ProxyServer::new(config).with_transparent_tls(self.transparent_proxy);
        match self.runtime.block_on(proxy.start()) {
            Ok(server) => {
                let local_addr = server.local_addr();
                self.stats = server.stats();
                self.server = Some(server);
                tracing::info!(%local_addr, "proxy local iniciado");

                if self.transparent_proxy {
                    match transparent::TransparentProxy::enable() {
                        Ok(capture) => {
                            self.transparent = Some(capture);
                            tracing::info!("captura transparente TLS activada");
                        }
                        Err(error) => {
                            tracing::warn!(%error, "no se pudo activar la captura transparente");
                        }
                    }
                }

                if self.use_system_proxy {
                    match sysproxy::enable(local_addr) {
                        Ok(()) => {
                            set_system_proxy_active(true);
                            self.system_proxy_on = true;
                            tracing::info!(%local_addr, "proxy del sistema activado");
                            let capture = if self.transparent.is_some() {
                                " Captura HTTPS transparente activada."
                            } else {
                                ""
                            };
                            self.status = format!(
                                "Escuchando en http://{local_addr}. Proxy del sistema activado.{capture}"
                            );
                            self.status_is_error = false;
                        }
                        Err(error) => {
                            tracing::warn!(%error, %local_addr, "no se pudo activar el proxy del sistema");
                            self.status = format!(
                                "Escuchando en http://{local_addr}, pero no se pudo cambiar el proxy del sistema: {error}"
                            );
                            self.status_is_error = true;
                            self.save_prefs();
                            return;
                        }
                    }
                } else {
                    tracing::info!("proxy del sistema desactivado en las preferencias");
                    let capture = if self.transparent.is_some() {
                        " Captura HTTPS transparente activada."
                    } else {
                        ""
                    };
                    self.status = format!("Escuchando en http://{local_addr}.{capture}");
                    self.status_is_error = false;
                }

                self.save_prefs();
            }
            Err(error) => self.fail(format!("No se pudo arrancar el proxy: {error}")),
        }
    }

    fn stop(&mut self) {
        tracing::info!("solicitud de desconexión");
        if let Some(mut capture) = self.transparent.take() {
            capture.disable();
            tracing::info!("captura transparente desactivada");
        }
        if let Some(server) = self.server.take() {
            self.runtime.block_on(server.shutdown());
            self.stats = ProxyStats::default();
        }

        if self.system_proxy_on {
            match sysproxy::disable() {
                Ok(()) => {
                    set_system_proxy_active(false);
                    self.system_proxy_on = false;
                    tracing::info!("proxy del sistema restaurado");
                }
                Err(error) => {
                    tracing::warn!(%error, "no se pudo restaurar el proxy del sistema");
                    self.status =
                        format!("Proxy detenido, pero no se pudo restaurar el sistema: {error}");
                    self.status_is_error = true;
                    return;
                }
            }
        }

        self.status = "Detenido.".to_string();
        self.status_is_error = false;
    }

    /// Guarda las preferencias no secretas. Un fallo aquí no debe molestar al
    /// usuario: solo se registra.
    fn save_prefs(&self) {
        // El atajo de depuración para capturas no debe tocar las preferencias
        // reales del usuario.
        #[cfg(debug_assertions)]
        if std::env::var_os("UPR_PROXY_AUTOSTART").is_some() {
            return;
        }

        let prefs = Prefs {
            upstream_host: self.upstream_host.trim().to_string(),
            upstream_port: self.upstream_port.trim().parse().unwrap_or(0),
            local_port: DEFAULT_LISTEN_PORT,
            use_system_proxy: self.use_system_proxy,
            transparent_proxy: self.transparent_proxy,
            portal_on_start: self.portal_on_start,
            close_to_tray: self.close_to_tray,
        };

        if let Err(error) = prefs.save() {
            tracing::warn!(%error, "no se pudieron guardar las preferencias");
        }
    }

    fn probe(&mut self) {
        let config = match self.config() {
            Ok(config) => config,
            Err(message) => return self.fail(message),
        };

        let tx = self.tx.clone();
        self.busy = Some("Probando el proxy…");
        tracing::info!(
            upstream = %format!("{}:{}", config.upstream_host, config.upstream_port),
            "prueba manual del proxy"
        );
        self.runtime.spawn(async move {
            let result = probe::check(&config).await;
            let _ = tx.send(Message::Probe(result));
        });
    }

    fn portal_login(&mut self) {
        let on_upr = match network::is_on_upr_network() {
            Ok(value) => value,
            Err(error) => {
                tracing::warn!(%error, "no se pudieron leer las interfaces de red");
                false
            }
        };
        if !on_upr {
            return self.fail("No pareces estar en la red de la UPR (10.2.x.x).".to_string());
        }

        let config = match self.config() {
            Ok(config) => config,
            Err(message) => return self.fail(message),
        };

        let tx = self.tx.clone();
        self.busy = Some("Iniciando sesión en el portal…");
        tracing::info!("inicio de sesión manual en el portal");
        self.runtime.spawn(async move {
            let outcome = portal::ensure_access(&config, Duration::from_secs(15)).await;
            let _ = tx.send(Message::Portal(outcome));
        });
    }

    fn save_credentials(&mut self) {
        if self.user.trim().is_empty() || self.password.is_empty() {
            return self
                .fail("Escribe el usuario y la contraseña antes de guardarlos.".to_string());
        }

        let credentials = Credentials::new(self.user.trim(), self.password.clone());
        let tx = self.tx.clone();
        self.busy = Some("Guardando credenciales…");

        // El llavero puede mostrar un diálogo del sistema: no bloquear la UI.
        std::thread::spawn(move || {
            let _ = tx.send(Message::Saved(
                creds::save(&credentials).map_err(|error| error.to_string()),
            ));
        });
    }

    fn fail(&mut self, message: impl Into<String>) {
        self.status = message.into();
        self.status_is_error = true;
        self.busy = None;
        tracing::warn!(motivo = %self.status, "operación fallida");
    }

    fn drain_messages(&mut self) {
        while let Ok(message) = self.rx.try_recv() {
            self.busy = None;
            match message {
                Message::Preflight(Ok(config)) => self.start_server(config),
                Message::Preflight(Err(message)) => self.fail(message),
                Message::Probe(result) => {
                    if result.is_ok() {
                        tracing::info!(mensaje = %result.message, "prueba manual correcta");
                    } else {
                        tracing::warn!(
                            estado = ?result.status,
                            mensaje = %result.message,
                            "prueba manual fallida"
                        );
                    }
                    self.status_is_error = !result.is_ok();
                    self.status = result.message;
                }
                Message::Portal(outcome) => {
                    if outcome.ok {
                        tracing::info!(mensaje = %outcome.message, "portal: acceso correcto");
                    } else {
                        tracing::warn!(
                            rechazo_credenciales = outcome.auth_rejected,
                            mensaje = %outcome.message,
                            "portal: acceso fallido"
                        );
                    }
                    self.status_is_error = !outcome.ok;
                    self.status = outcome.message;
                }
                Message::Saved(Ok(())) => {
                    tracing::info!("credenciales guardadas en el llavero del sistema");
                    self.status = "Credenciales guardadas en el llavero del sistema.".to_string();
                    self.status_is_error = false;
                }
                Message::Saved(Err(error)) => {
                    tracing::warn!(%error, "no se pudieron guardar las credenciales");
                    self.status = format!("No se pudieron guardar las credenciales: {error}");
                    self.status_is_error = true;
                }
                Message::Signal => {
                    tracing::info!("señal de cierre recibida");
                    self.pending_quit = true;
                }
            }
        }
    }

    /// Aspecto del estado actual. Distingue «activo con avisos» de «conectado»
    /// y de «desconectado», para que un fallo del proxy del sistema no se
    /// disfrace de éxito.
    fn tone(&self) -> Tone {
        if self.busy.is_some() {
            Tone::Busy
        } else if self.server.is_some() {
            if self.status_is_error {
                Tone::Warning
            } else {
                Tone::Running
            }
        } else if self.status_is_error {
            Tone::Error
        } else {
            Tone::Idle
        }
    }

    /// Medidas de la página según el ancho disponible.
    fn page_metrics(&self, outer: f32) -> (Breakpoint, f32, f32) {
        let breakpoint = Breakpoint::of(outer);
        let page_width = (outer - 2.0 * breakpoint.page_pad()).clamp(280.0, MAX_CONTENT);
        let offset = ((outer - page_width) / 2.0).max(0.0);
        (breakpoint, page_width, offset)
    }

    fn header(&self, ui: &mut egui::Ui) {
        let width = ui.available_width();
        let breakpoint = Breakpoint::of(width);
        let compact = breakpoint.compact();
        let height = if compact { 118.0 } else { 148.0 };
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
        let painter = ui.painter();

        paint_hero(painter, rect);
        painter.add(egui::Shape::convex_polygon(
            vec![
                egui::pos2(rect.right() - 320.0, rect.top()),
                rect.right_top(),
                rect.right_bottom(),
            ],
            egui::Color32::from_white_alpha(6),
            egui::Stroke::NONE,
        ));
        painter.circle_filled(
            egui::pos2(rect.right() - 90.0, rect.top() + 4.0),
            150.0,
            egui::Color32::from_white_alpha(7),
        );
        painter.circle_filled(
            egui::pos2(rect.right() - 24.0, rect.bottom() + 12.0),
            84.0,
            egui::Color32::from_white_alpha(5),
        );
        painter.circle_stroke(
            egui::pos2(rect.right() - 230.0, rect.bottom() - 18.0),
            96.0,
            egui::Stroke::new(1.0, egui::Color32::from_white_alpha(12)),
        );
        painter.circle_stroke(
            egui::pos2(rect.right() - 230.0, rect.bottom() - 18.0),
            132.0,
            egui::Stroke::new(1.0, egui::Color32::from_white_alpha(7)),
        );

        let (_, page_width, offset) = self.page_metrics(width);
        let content_left = offset;
        let center_y = rect.center().y;

        let logo_size = if compact { 48.0 } else { 60.0 };
        let logo_rect = egui::Rect::from_center_size(
            egui::pos2(content_left + logo_size / 2.0, center_y),
            egui::vec2(logo_size, logo_size),
        );
        painter.rect_filled(
            logo_rect,
            egui::CornerRadius::same(if compact { 14 } else { 17 }),
            WHITE,
        );
        painter.image(
            self.logo.id(),
            logo_rect.shrink(if compact { 5.0 } else { 6.0 }),
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            WHITE,
        );

        let text_left = logo_rect.right() + if compact { 14.0 } else { 16.0 };
        let title = painter.layout_no_wrap(
            "UPR Proxy".to_owned(),
            bold(if compact { 21.0 } else { 26.0 }),
            WHITE,
        );
        let needed = text_left + title.size().x + 14.0;

        // Píldora de estado: se acorta y, si no cabe, queda solo el punto.
        let tone = self.tone();
        let mut label = if compact {
            tone.short_title()
        } else {
            tone.title()
        };
        let mut galley = painter.layout_no_wrap(label.to_owned(), semibold(12.0), WHITE);
        let mut pill_width = 25.0 + 9.0 + galley.size().x + 14.0;
        let mut pill_left = content_left + page_width - pill_width;

        if pill_left < needed {
            label = tone.short_title();
            galley = painter.layout_no_wrap(label.to_owned(), semibold(12.0), WHITE);
            pill_width = 25.0 + 9.0 + galley.size().x + 14.0;
            pill_left = content_left + page_width - pill_width;
        }
        if pill_left < needed {
            label = "";
            galley = painter.layout_no_wrap(String::new(), semibold(12.0), WHITE);
            pill_width = 30.0;
            pill_left = content_left + page_width - pill_width;
        }

        painter.galley(
            egui::pos2(text_left, center_y - 9.0 - title.size().y / 2.0),
            title,
            WHITE,
        );

        let subtitle = "Universidad de Pinar del Río";
        let subtitle_galley = painter.layout_no_wrap(
            subtitle.to_owned(),
            medium(if compact { 11.5 } else { 12.5 }),
            GREEN_MINT,
        );
        if text_left + subtitle_galley.size().x <= pill_left - 12.0 {
            painter.galley(
                egui::pos2(text_left, center_y + 11.0),
                subtitle_galley,
                GREEN_MINT,
            );
        }

        let pill_rect = egui::Rect::from_min_size(
            egui::pos2(pill_left, center_y - 16.0),
            egui::vec2(pill_width, 32.0),
        );
        painter.rect_filled(
            pill_rect,
            egui::CornerRadius::same(100),
            egui::Color32::from_white_alpha(26),
        );
        painter.rect_stroke(
            pill_rect,
            egui::CornerRadius::same(100),
            egui::Stroke::new(1.0, egui::Color32::from_white_alpha(34)),
            egui::StrokeKind::Inside,
        );

        if label.is_empty() {
            status_dot(
                ui,
                pill_rect.center(),
                5.0,
                tone.hero_dot(),
                self.busy.is_some(),
            );
        } else {
            status_dot(
                ui,
                egui::pos2(pill_rect.left() + 15.0, center_y),
                4.5,
                tone.hero_dot(),
                self.busy.is_some(),
            );
            painter.galley(
                egui::pos2(pill_rect.left() + 25.0, center_y - galley.size().y / 2.0),
                galley,
                WHITE,
            );
        }
    }

    fn connection_card(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            card_header(ui, Icon::Bolt, "Conexión", "Estado del proxy local");
            ui.add_space(16.0);

            let tone = self.tone();
            egui::Frame::NONE
                .fill(tone.soft_bg())
                .corner_radius(egui::CornerRadius::same(14))
                .stroke(egui::Stroke::new(1.0, tone.soft_border()))
                .inner_margin(egui::Margin::symmetric(16, 14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::hover());
                        status_dot(ui, rect.center(), 7.0, tone.dot(), self.busy.is_some());
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new(tone.title())
                                .font(bold(23.0))
                                .color(tone.text()),
                        );
                        if self.busy.is_some() {
                            ui.add(egui::Spinner::new().size(16.0).color(GREEN));
                        }
                    });

                    ui.add_space(3.0);
                    ui.label(
                        egui::RichText::new(&self.status)
                            .font(medium(12.5))
                            .color(if self.status_is_error { RED } else { GRAY }),
                    );

                    if self.server.is_some() {
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            let (text, fg, bg) = if self.system_proxy_on {
                                ("Proxy del sistema activo", GREEN_DARK, WHITE)
                            } else if self.use_system_proxy {
                                ("Proxy del sistema sin aplicar", AMBER_DARK, WHITE)
                            } else {
                                ("Solo proxy local", GRAY, BG)
                            };
                            chip(ui, text, fg, bg);
                        });
                    }
                });

            ui.add_space(16.0);
            divider(ui);
            ui.add_space(16.0);

            let running = self.server.is_some();
            let server_addr = self
                .server
                .as_ref()
                .map(|server| server.local_addr().to_string());
            let server_value = server_addr.clone().unwrap_or_else(|| "—".to_string());
            let copied = self
                .copied_at
                .is_some_and(|at| at.elapsed() < Duration::from_millis(1600));
            let server_detail = if running {
                Some(if copied {
                    "Copiado"
                } else {
                    "Clic para copiar"
                })
            } else {
                None
            };

            let gap = 10.0;
            let tile_width = ((ui.available_width() - gap) / 2.0).max(60.0);
            let connections = if running {
                self.stats.connections.to_string()
            } else {
                "—".to_string()
            };
            let connections_detail = if running {
                Some(format!("{} activas", self.stats.active))
            } else {
                None
            };
            let down = if running {
                format!("↓ {}", format_bytes(self.stats.bytes_down))
            } else {
                "—".to_string()
            };
            let up = if running {
                format!("↑ {}", format_bytes(self.stats.bytes_up))
            } else {
                "—".to_string()
            };
            let uptime = if running {
                format_uptime(self.stats.uptime)
            } else {
                "—".to_string()
            };

            egui::Grid::new("metricas")
                .num_columns(2)
                .spacing([gap, gap])
                .show(ui, |ui| {
                    let server = metric_tile(
                        ui,
                        tile_width,
                        "Servidor local",
                        &server_value,
                        server_detail,
                        running,
                    );
                    if server.clicked() {
                        if let Some(addr) = &server_addr {
                            copy_to_clipboard(ui.ctx(), format!("http://{addr}"));
                            tracing::info!(%addr, "dirección local copiada al portapapeles");
                            self.copied_at = Some(std::time::Instant::now());
                            ui.ctx().request_repaint_after(Duration::from_millis(1700));
                        }
                    }
                    metric_tile(
                        ui,
                        tile_width,
                        "Conexiones",
                        &connections,
                        connections_detail.as_deref(),
                        false,
                    );
                    ui.end_row();
                    metric_tile(ui, tile_width, "Tráfico", &down, Some(&up), false);
                    metric_tile(ui, tile_width, "Tiempo activo", &uptime, None, false);
                    ui.end_row();
                });

            ui.add_space(18.0);
            let response = primary_button(
                ui,
                if running { "Desconectar" } else { "Conectar" },
                if running {
                    PrimaryTone::Disconnect
                } else {
                    PrimaryTone::Connect
                },
                self.busy.is_none(),
            );
            if response.clicked() {
                if running {
                    self.stop();
                } else {
                    self.start();
                }
            }

            ui.add_space(10.0);
            self.quick_actions(ui);
        });
    }

    fn quick_actions(&mut self, ui: &mut egui::Ui) {
        let idle = self.busy.is_none();
        let gap = 8.0;
        let width = ((ui.available_width() - gap) / 2.0).max(60.0);

        ui.horizontal(|ui| {
            let probe = soft_button_icon(ui, width, 40.0, "Probar", Icon::Pulse, idle)
                .on_hover_text("Comprueba DNS, TCP y credenciales contra el proxy UPR");
            if probe.clicked() {
                self.probe();
            }

            let portal = soft_button_icon(ui, width, 40.0, "Portal", Icon::Login, idle)
                .on_hover_text("Inicia sesión en el portal cautivo del campus");
            if portal.clicked() {
                self.portal_login();
            }
        });

        ui.add_space(gap);
        ui.horizontal(|ui| {
            let intranet = soft_button_icon(ui, width, 40.0, "Intranet", Icon::Globe, true)
                .on_hover_text("Abre la intranet de la UPR en el navegador");
            if intranet.clicked() {
                if let Err(error) = open_url(INTRANET_URL) {
                    self.fail(error);
                }
            }

            let logs = soft_button_icon(ui, width, 40.0, "Registro", Icon::Log, true)
                .on_hover_text("Muestra los mensajes de la app para diagnosticar fallos");
            if logs.clicked() {
                self.show_logs = true;
                self.log_copied_at = None;
            }
        });
    }

    fn account_card(&mut self, ui: &mut egui::Ui) {
        let running = self.server.is_some();

        card(ui, |ui| {
            card_header(
                ui,
                Icon::User,
                "Cuenta",
                "Credenciales del portal de la UPR",
            );

            if running {
                ui.add_space(12.0);
                locked_note(ui, "El proxy está activo. Deténlo para editar la cuenta.");
            }

            ui.add_space(16.0);
            ui.add_enabled_ui(!running, |ui| {
                field_label(ui, "Usuario del portal");
                text_input(
                    ui,
                    [ui.available_width(), 42.0],
                    &mut self.user,
                    "usuario",
                    false,
                );

                ui.add_space(10.0);
                field_label(ui, "Contraseña");
                let available = ui.available_width();
                let toggle_width = 76.0;
                ui.horizontal(|ui| {
                    let input_width = (available - toggle_width - 8.0).max(80.0);
                    text_input(
                        ui,
                        [input_width, 42.0],
                        &mut self.password,
                        "contraseña",
                        !self.show_password,
                    );
                    let label = if self.show_password { "Ocultar" } else { "Ver" };
                    if soft_button(ui, toggle_width, 42.0, label, true).clicked() {
                        self.show_password = !self.show_password;
                    }
                });

                ui.add_space(14.0);
                let save_width = ui.available_width();
                if soft_button(
                    ui,
                    save_width,
                    40.0,
                    "Guardar credenciales",
                    self.busy.is_none(),
                )
                .clicked()
                {
                    self.save_credentials();
                }
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("Se guardan en el llavero del sistema.")
                        .font(medium(10.5))
                        .color(GRAY_LIGHT),
                );
            });
        });
    }

    fn network_card(&mut self, ui: &mut egui::Ui) {
        let running = self.server.is_some();

        card(ui, |ui| {
            card_header(ui, Icon::Globe, "Red", "Servidor de la UPR");

            if running {
                ui.add_space(12.0);
                locked_note(ui, "Detén el proxy para cambiar el servidor.");
            }

            ui.add_space(16.0);
            ui.add_enabled_ui(!running, |ui| {
                field_label(ui, "Proxy de la UPR");
                let available = ui.available_width();
                let port_width = 84.0;
                let host_width = (available - port_width - 24.0).max(100.0);
                ui.horizontal(|ui| {
                    text_input(
                        ui,
                        [host_width, 42.0],
                        &mut self.upstream_host,
                        "proxy.upr.edu.cu",
                        false,
                    );
                    ui.label(
                        egui::RichText::new(":")
                            .font(medium(14.0))
                            .color(GRAY_LIGHT),
                    );
                    text_input(
                        ui,
                        [port_width, 42.0],
                        &mut self.upstream_port,
                        "8080",
                        false,
                    );
                });
            });
        });
    }

    fn system_card(&mut self, ui: &mut egui::Ui) {
        let mut new_autostart = self.autostart;
        let before = (
            self.use_system_proxy,
            self.transparent_proxy,
            self.portal_on_start,
            self.close_to_tray,
        );

        card(ui, |ui| {
            card_header(
                ui,
                Icon::Sliders,
                "Sistema",
                "Arranque y preferencias de la app",
            );
            ui.add_space(10.0);

            let mut autostart_on = self.autostart;
            if toggle_row(
                ui,
                &mut autostart_on,
                "Arrancar al iniciar sesión",
                "Abre la app sola al entrar en el escritorio",
            ) {
                new_autostart = autostart_on;
            }

            toggle_row(
                ui,
                &mut self.use_system_proxy,
                "Configurar el proxy del sistema",
                "Apunta las apps del sistema al proxy local al conectar",
            );

            #[cfg(target_os = "linux")]
            toggle_row(
                ui,
                &mut self.transparent_proxy,
                "Capturar todo el tráfico HTTPS",
                "Como la app Android: WhatsApp y Telegram sin configurar proxy",
            );

            toggle_row(
                ui,
                &mut self.portal_on_start,
                "Iniciar sesión en el portal al conectar",
                "Si el proxy no responde, autentica el portal (red 10.2.x.x)",
            );

            toggle_row(
                ui,
                &mut self.close_to_tray,
                "Cerrar la ventana a la bandeja",
                "El proxy sigue activo en segundo plano",
            );
        });

        if new_autostart != self.autostart {
            self.apply_autostart(new_autostart);
        }

        let after = (
            self.use_system_proxy,
            self.transparent_proxy,
            self.portal_on_start,
            self.close_to_tray,
        );
        if after != before {
            self.save_prefs();
        }
    }

    /// Página completa: cabecera y tarjetas en una o dos columnas.
    fn page(&mut self, ui: &mut egui::Ui) {
        self.header(ui);
        ui.add_space(-HERO_OVERLAP);

        let outer = ui.available_width();
        let (breakpoint, page_width, offset) = self.page_metrics(outer);

        ui.horizontal_top(|ui| {
            ui.add_space(offset);
            ui.vertical(|ui| {
                ui.set_width(page_width);

                if breakpoint.compact() {
                    self.connection_card(ui);
                    ui.add_space(breakpoint.gap());
                    self.account_card(ui);
                    ui.add_space(breakpoint.gap());
                    self.network_card(ui);
                    ui.add_space(breakpoint.gap());
                    self.system_card(ui);
                } else {
                    let columns = page_width - breakpoint.gap();
                    let left = (columns * 0.45).round();
                    let right = columns - left;

                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(left);
                            self.connection_card(ui);
                            ui.add_space(breakpoint.gap());
                            self.system_card(ui);
                        });
                        ui.add_space(breakpoint.gap());
                        ui.vertical(|ui| {
                            ui.set_width(right);
                            self.account_card(ui);
                            ui.add_space(breakpoint.gap());
                            self.network_card(ui);
                        });
                    });
                }

                self.footer(ui);
                ui.add_space(28.0);
            });
        });
    }

    fn apply_autostart(&mut self, enabled: bool) {
        let result = if enabled {
            autostart::enable()
        } else {
            autostart::disable()
        };

        match result {
            Ok(()) => {
                self.autostart = enabled;
                self.status = if enabled {
                    "Arranque automático activado.".to_string()
                } else {
                    "Arranque automático desactivado.".to_string()
                };
                self.status_is_error = false;
            }
            Err(error) => {
                self.fail(format!(
                    "No se pudo cambiar el arranque automático: {error}"
                ));
            }
        }
    }

    fn init_tray(&mut self, ctx: &egui::Context) {
        if self.tray_ready {
            return;
        }
        self.tray_ready = true;

        match tray::Tray::new() {
            Some(tray) => {
                tray.set_running(self.server.is_some());
                tray.listen(ctx.clone());
                self.tray = Some(tray);
                tracing::info!("icono de bandeja listo");
            }
            None => {
                tracing::warn!("no se pudo crear el icono de bandeja");
                // Sin bandeja, una ventana oculta dejaría la app inalcanzable.
                if self.started_hidden {
                    self.started_hidden = false;
                    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    self.fail(
                        "No se pudo crear el icono de bandeja; la ventana queda visible."
                            .to_string(),
                    );
                }
            }
        }
    }

    fn handle_tray(&mut self, ctx: &egui::Context) {
        let actions: Vec<TrayAction> = self
            .tray
            .as_mut()
            .map(|tray| tray.poll())
            .unwrap_or_default();

        for action in actions {
            match action {
                TrayAction::Open => {
                    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                TrayAction::Toggle => {
                    if self.server.is_some() {
                        self.stop();
                    } else {
                        self.start();
                    }
                }
                TrayAction::Portal => self.portal_login(),
                TrayAction::Quit => {
                    self.quitting = true;
                    self.shutdown();
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }

        if let Some(tray) = &self.tray {
            tray.set_running(self.server.is_some());
        }
    }

    /// Detiene el proxy y restaura el sistema antes de cerrar.
    fn shutdown(&mut self) {
        if self.server.is_some() {
            self.stop();
        }
        self.save_prefs();
        self.tray = None;
    }

    fn logs_window(&mut self, ctx: &egui::Context) {
        if !self.show_logs {
            return;
        }

        let lines = logging::snapshot();
        let log_height = (ctx.content_rect().height() * 0.42).clamp(200.0, 440.0);
        let copied = self
            .log_copied_at
            .is_some_and(|at| at.elapsed() < Duration::from_millis(1600));

        let window = egui::Window::new("Registro")
            .title_bar(false)
            .collapsible(false)
            .resizable(true)
            .default_size([720.0, 460.0])
            .min_size([380.0, 320.0])
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .frame(
                egui::Frame::NONE
                    .fill(WHITE)
                    .corner_radius(egui::CornerRadius::same(18))
                    .inner_margin(egui::Margin::same(18))
                    .stroke(egui::Stroke::new(1.0, BORDER))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 10],
                        blur: 32,
                        spread: 0,
                        color: egui::Color32::from_black_alpha(28),
                    }),
            );

        window.show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Registro")
                        .font(bold(16.0))
                        .color(GREEN_DARK),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if soft_button(ui, 74.0, 28.0, "Cerrar", true).clicked() {
                        self.show_logs = false;
                    }
                });
            });
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(
                    "Solo se muestra el registro de esta sesión; no se guarda en disco.",
                )
                .font(medium(10.5))
                .color(GRAY_LIGHT),
            );

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let copy_label = if copied { "Copiado" } else { "Copiar" };
                if soft_button_icon(ui, 120.0, 34.0, copy_label, Icon::Log, !lines.is_empty())
                    .on_hover_text("Copia todo el registro al portapapeles")
                    .clicked()
                {
                    copy_to_clipboard(ctx, lines.join("\n"));
                    tracing::info!(lineas = lines.len(), "registro copiado al portapapeles");
                    self.log_copied_at = Some(std::time::Instant::now());
                    ctx.request_repaint_after(Duration::from_millis(1700));
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!("{} líneas", lines.len()))
                            .font(medium(10.5))
                            .color(GRAY_LIGHT),
                    );
                });
            });

            ui.add_space(10.0);
            egui::Frame::NONE
                .fill(SURFACE_SOFT)
                .corner_radius(egui::CornerRadius::same(12))
                .stroke(egui::Stroke::new(1.0, BORDER))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::ScrollArea::vertical()
                        .id_salt("visor-registro")
                        .stick_to_bottom(true)
                        .max_height(log_height)
                        .min_scrolled_height(log_height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if lines.is_empty() {
                                ui.label(
                                    egui::RichText::new("Aún no hay mensajes de registro.")
                                        .font(medium(12.0))
                                        .color(GRAY_LIGHT),
                                );
                            }
                            for line in &lines {
                                let color = if line.contains("ERROR") {
                                    RED
                                } else if line.contains(" WARN") {
                                    AMBER_DARK
                                } else if line.contains(" INFO") {
                                    GREEN_DARK
                                } else {
                                    GRAY
                                };
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(line)
                                            .font(egui::FontId::new(
                                                11.0,
                                                egui::FontFamily::Monospace,
                                            ))
                                            .color(color),
                                    )
                                    .wrap()
                                    .selectable(true),
                                );
                            }
                        });
                });
        });
    }

    fn footer(&self, ui: &mut egui::Ui) {
        ui.add_space(22.0);
        ui.vertical_centered(|ui| {
            ui.label(
                egui::RichText::new(format!(
                    "UPR Proxy Desktop · {} · versión {}",
                    PLATFORM,
                    env!("CARGO_PKG_VERSION")
                ))
                .font(medium(10.0))
                .color(GRAY_LIGHT),
            );
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.drain_messages();
        if let Some(server) = &self.server {
            self.stats = server.stats();
        }

        if self.pending_quit && !self.quitting {
            self.quitting = true;
            self.shutdown();
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }

        self.init_tray(ui.ctx());
        self.handle_tray(ui.ctx());

        if ui.ctx().input(|input| input.viewport().close_requested())
            && !self.quitting
            && self.close_to_tray
            && self.tray.is_some()
        {
            ui.ctx().send_viewport_cmd(ViewportCommand::CancelClose);
            ui.ctx().send_viewport_cmd(ViewportCommand::Visible(false));
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG))
            .show(ui, |ui| {
                #[allow(unused_mut)]
                let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
                // Solo en depuración: permite capturar la página desplazada.
                #[cfg(debug_assertions)]
                if let Some(offset) = std::env::var("UPR_PROXY_SCROLL_Y")
                    .ok()
                    .and_then(|value| value.parse::<f32>().ok())
                {
                    area = area.vertical_scroll_offset(offset);
                }
                area.show(ui, |ui| {
                    self.page(ui);
                });
            });

        self.logs_window(ui.ctx());

        if self.show_logs {
            // Refresca el visor sin gastar más de lo necesario.
            ui.ctx().request_repaint_after(Duration::from_millis(400));
        }
        if self.busy.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(120));
        } else if self.server.is_some() {
            // Las métricas se actualizan cada segundo; no hace falta más.
            ui.ctx().request_repaint_after(Duration::from_millis(1000));
        }

        #[cfg(debug_assertions)]
        self.capture_screenshot(ui.ctx());
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.shutdown();
    }
}

#[cfg(debug_assertions)]
impl App {
    /// Captura la ventana a un PPM cuando `UPR_PROXY_SCREENSHOT` está definido.
    /// Solo existe en compilaciones de depuración.
    fn capture_screenshot(&mut self, ctx: &egui::Context) {
        if self.screenshot_taken {
            return;
        }
        let Some(path) = self.screenshot_path.clone() else {
            return;
        };

        // Deja pasar unos fotogramas para que el estado asíncrono (conexión,
        // métricas) se asiente antes de capturar.
        let delay = std::env::var("UPR_PROXY_SCREENSHOT_DELAY_MS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .map_or(Duration::from_millis(250), Duration::from_millis);
        let elapsed = self.screenshot_start.elapsed();
        if elapsed < delay {
            ctx.request_repaint_after(delay - elapsed);
            return;
        }

        self.screenshot_taken = true;
        ctx.request_screenshot(move |image| {
            if let Err(error) = write_ppm(&image, &path) {
                eprintln!("no se pudo guardar la captura: {error}");
            }
            std::process::exit(0);
        });
        ctx.request_repaint();
    }
}

#[cfg(debug_assertions)]
fn write_ppm(image: &egui::ColorImage, path: &std::path::Path) -> std::io::Result<()> {
    use std::io::Write as _;

    let mut file = std::fs::File::create(path)?;
    write!(file, "P6\n{} {}\n255\n", image.width(), image.height())?;
    for pixel in image.pixels() {
        file.write_all(&[pixel.r(), pixel.g(), pixel.b()])?;
    }
    Ok(())
}

impl Drop for App {
    fn drop(&mut self) {
        if let Some(mut capture) = self.transparent.take() {
            capture.disable();
        }
        if let Some(server) = self.server.take() {
            self.runtime.block_on(server.shutdown());
        }
        // Si por cualquier motivo el proxy del sistema seguía puesto, se quita.
        restore_system_proxy();
    }
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }

    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn format_uptime(uptime: Duration) -> String {
    let total = uptime.as_secs();
    let days = total / 86_400;
    let hours = (total % 86_400) / 3_600;
    let minutes = (total % 3_600) / 60;
    let seconds = total % 60;

    if days > 0 {
        format!("{days}d {hours:02}:{minutes:02}:{seconds:02}")
    } else {
        format!("{hours:02}:{minutes:02}:{seconds:02}")
    }
}

fn open_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = Command::new("cmd");
        command.args(["/C", "start", ""]);
        command
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = Command::new("xdg-open");

    command
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("No se pudo abrir el navegador: {error}"))
}

// En Windows la app es gráfica: sin este atributo se abre además una consola.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(debug_assertions)]
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use eframe::egui::{self, FontFamily, ViewportCommand};
use upr_proxy_core::{
    Config, Credentials, PortalOutcome, Prefs, ProbeResult, ProbeStatus, ProxyServer, ProxyStats,
    RunningServer, autostart, creds, network, portal, probe, sysproxy,
};

mod icon;
mod logging;
mod tray;

use tray::TrayAction;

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

/// Ancho máximo del contenido. En ventanas maximizadas las tarjetas se quedan
/// centradas en vez de estirarse de borde a borde.
const MAX_CONTENT: f32 = 1080.0;
const PAGE_PAD: f32 = 24.0;
const CARD_GAP: f32 = 18.0;
/// A partir de este ancho las dos columnas caben con holgura.
const TWO_COLUMNS_MIN: f32 = 880.0;

// Paleta basada en la app móvil de UPR Proxy.
const HERO_LEFT: egui::Color32 = egui::Color32::from_rgb(0x0D, 0x3A, 0x22);
const HERO_RIGHT: egui::Color32 = egui::Color32::from_rgb(0x24, 0x7A, 0x4B);
const GREEN_DARK: egui::Color32 = egui::Color32::from_rgb(0x12, 0x4A, 0x2D);
const GREEN: egui::Color32 = egui::Color32::from_rgb(0x1B, 0x7D, 0x47);
const GREEN_BRIGHT: egui::Color32 = egui::Color32::from_rgb(0x24, 0xA5, 0x5D);
const GREEN_SOFT: egui::Color32 = egui::Color32::from_rgb(0xEC, 0xF6, 0xF0);
const GREEN_MINT: egui::Color32 = egui::Color32::from_rgb(0xBF, 0xE6, 0xCE);
const BORDER: egui::Color32 = egui::Color32::from_rgb(0xE1, 0xEB, 0xE5);
const BORDER_STRONG: egui::Color32 = egui::Color32::from_rgb(0xD3, 0xE2, 0xD9);
const BG: egui::Color32 = egui::Color32::from_rgb(0xF4, 0xF7, 0xF5);
const WHITE: egui::Color32 = egui::Color32::WHITE;
const TEXT: egui::Color32 = egui::Color32::from_rgb(0x17, 0x25, 0x1D);
const GRAY: egui::Color32 = egui::Color32::from_rgb(0x5C, 0x6E, 0x64);
const GRAY_LIGHT: egui::Color32 = egui::Color32::from_rgb(0x89, 0x9A, 0x90);
const RED: egui::Color32 = egui::Color32::from_rgb(0xC9, 0x3D, 0x2E);
const AMBER: egui::Color32 = egui::Color32::from_rgb(0xD9, 0x92, 0x23);
const AMBER_DARK: egui::Color32 = egui::Color32::from_rgb(0x8A, 0x5D, 0x14);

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
    let mut inner_size = egui::vec2(960.0, 780.0);

    // Solo en depuración: permite capturar la ventana a otros tamaños.
    #[cfg(debug_assertions)]
    if let Some(size) = debug_window_size() {
        inner_size = size;
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(inner_size)
            .with_min_inner_size([520.0, 600.0])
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

/// Si la app se cierra de golpe, el proxy del sistema no puede quedarse puesto:
/// dejaría al equipo sin red. El enganche de pánico lo restaura.
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_system_proxy();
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
    local_port: String,
    server: Option<RunningServer>,
    stats: ProxyStats,
    use_system_proxy: bool,
    portal_on_start: bool,
    system_proxy_on: bool,
    busy: Option<&'static str>,
    status: String,
    status_is_error: bool,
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
    screenshot_taken: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, args: Args) -> Self {
        cc.egui_ctx.set_theme(egui::ThemePreference::Light);
        install_fonts(&cc.egui_ctx);
        cc.egui_ctx.all_styles_mut(|style| {
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(14.0, 8.0);
            style.visuals.panel_fill = BG;
            style.visuals.window_fill = BG;
            style.visuals.override_text_color = Some(TEXT);
            style.visuals.extreme_bg_color = egui::Color32::from_rgb(0xF6, 0xFA, 0xF7);
            style.visuals.faint_bg_color = egui::Color32::from_rgb(0xF6, 0xFA, 0xF7);
            style.visuals.selection.bg_fill = GREEN_MINT;
            style.visuals.selection.stroke = egui::Stroke::new(1.0, GREEN);
            style.visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, BORDER);
            style.visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(10);
            style.visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(10);
            style.visuals.widgets.active.corner_radius = egui::CornerRadius::same(10);
            style.visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, BORDER_STRONG);
            style.visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, GREEN_BRIGHT);
            style.visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, GREEN);
            style.text_styles.insert(
                egui::TextStyle::Body,
                egui::FontId::new(13.5, FontFamily::Proportional),
            );
            style.text_styles.insert(
                egui::TextStyle::Button,
                egui::FontId::new(13.5, FontFamily::Proportional),
            );
        });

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
            local_port: prefs.local_port.to_string(),
            server: None,
            stats: ProxyStats::default(),
            use_system_proxy: prefs.use_system_proxy,
            portal_on_start: prefs.portal_on_start,
            system_proxy_on: false,
            busy: None,
            status: "Pulsa Conectar para empezar.".to_string(),
            status_is_error: false,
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

        let local_port = match self.local_port.trim().parse::<u16>() {
            Ok(0) | Err(_) => return Err("El puerto local no es válido.".to_string()),
            Ok(port) => port,
        };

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
            listen: (std::net::Ipv4Addr::LOCALHOST, local_port).into(),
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
        self.busy = Some("Verificando el proxy…");
        self.status = "Comprobando el proxy de la UPR…".to_string();
        self.status_is_error = false;

        self.runtime.spawn(async move {
            let first = probe::check(&config).await;
            let result = match first.status {
                ProbeStatus::Ok => Ok(config),
                ProbeStatus::AuthFailed => Err(first.message),
                _ if try_portal && matches!(network::is_on_upr_network(), Ok(true)) => {
                    let outcome = portal::ensure_access(&config, Duration::from_secs(15)).await;
                    if outcome.ok {
                        Ok(config)
                    } else {
                        Err(outcome.message)
                    }
                }
                _ => Err(first.message),
            };
            let _ = tx.send(Message::Preflight(result));
        });
    }

    fn start_server(&mut self, config: Config) {
        match self.runtime.block_on(ProxyServer::new(config).start()) {
            Ok(server) => {
                let local_addr = server.local_addr();
                self.stats = server.stats();
                self.server = Some(server);

                if self.use_system_proxy {
                    match sysproxy::enable(local_addr) {
                        Ok(()) => {
                            set_system_proxy_active(true);
                            self.system_proxy_on = true;
                            self.status = format!(
                                "Escuchando en http://{local_addr}. Proxy del sistema activado."
                            );
                            self.status_is_error = false;
                        }
                        Err(error) => {
                            self.status = format!(
                                "Escuchando en http://{local_addr}, pero no se pudo cambiar el proxy del sistema: {error}"
                            );
                            self.status_is_error = true;
                            self.save_prefs();
                            return;
                        }
                    }
                } else {
                    self.status = format!("Escuchando en http://{local_addr}.");
                    self.status_is_error = false;
                }

                self.save_prefs();
            }
            Err(error) => self.fail(format!("No se pudo arrancar el proxy: {error}")),
        }
    }

    fn stop(&mut self) {
        if let Some(server) = self.server.take() {
            self.runtime.block_on(server.shutdown());
            self.stats = ProxyStats::default();
        }

        if self.system_proxy_on {
            match sysproxy::disable() {
                Ok(()) => {
                    set_system_proxy_active(false);
                    self.system_proxy_on = false;
                }
                Err(error) => {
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
        let prefs = Prefs {
            upstream_host: self.upstream_host.trim().to_string(),
            upstream_port: self.upstream_port.trim().parse().unwrap_or(0),
            local_port: self.local_port.trim().parse().unwrap_or(0),
            use_system_proxy: self.use_system_proxy,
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
        self.runtime.spawn(async move {
            let result = probe::check(&config).await;
            let _ = tx.send(Message::Probe(result));
        });
    }

    fn portal_login(&mut self) {
        if !matches!(network::is_on_upr_network(), Ok(true)) {
            return self.fail("No pareces estar en la red de la UPR (10.2.x.x).".to_string());
        }

        let config = match self.config() {
            Ok(config) => config,
            Err(message) => return self.fail(message),
        };

        let tx = self.tx.clone();
        self.busy = Some("Iniciando sesión en el portal…");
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
    }

    fn drain_messages(&mut self) {
        while let Ok(message) = self.rx.try_recv() {
            self.busy = None;
            match message {
                Message::Preflight(Ok(config)) => self.start_server(config),
                Message::Preflight(Err(message)) => self.fail(message),
                Message::Probe(result) => {
                    self.status_is_error = !result.is_ok();
                    self.status = result.message;
                }
                Message::Portal(outcome) => {
                    self.status_is_error = !outcome.ok;
                    self.status = outcome.message;
                }
                Message::Saved(Ok(())) => {
                    self.status = "Credenciales guardadas en el llavero del sistema.".to_string();
                    self.status_is_error = false;
                }
                Message::Saved(Err(error)) => {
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

    fn header(&self, ui: &mut egui::Ui) {
        let width = ui.available_width();
        let height = 132.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());

        paint_gradient(ui.painter(), rect, HERO_LEFT, HERO_RIGHT);
        // Halos decorativos: dan profundidad sin distraer.
        ui.painter().circle_filled(
            egui::pos2(rect.right() - 120.0, rect.top() + 10.0),
            130.0,
            egui::Color32::from_white_alpha(7),
        );
        ui.painter().circle_filled(
            egui::pos2(rect.right() - 20.0, rect.bottom() - 6.0),
            72.0,
            egui::Color32::from_white_alpha(6),
        );

        let content_width = (width.min(MAX_CONTENT) - 2.0 * PAGE_PAD).max(240.0);
        let content_left = rect.center().x - content_width / 2.0;
        let center_y = rect.center().y;

        // Logo sobre tarjeta blanca.
        let logo_size = 58.0;
        let logo_rect = egui::Rect::from_center_size(
            egui::pos2(content_left + logo_size / 2.0, center_y),
            egui::vec2(logo_size, logo_size),
        );
        ui.painter()
            .rect_filled(logo_rect, egui::CornerRadius::same(16), WHITE);
        ui.painter().image(
            self.logo.id(),
            logo_rect.shrink(6.0),
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );

        // Título y subtítulo.
        let text_left = logo_rect.right() + 16.0;
        ui.painter().text(
            egui::pos2(text_left, center_y - 8.0),
            egui::Align2::LEFT_CENTER,
            "UPR Proxy",
            bold(25.0),
            WHITE,
        );
        ui.painter().text(
            egui::pos2(text_left, center_y + 17.0),
            egui::Align2::LEFT_CENTER,
            "Universidad de Pinar del Río",
            medium(12.5),
            GREEN_MINT,
        );

        // Píldora de estado alineada al borde derecho del contenido.
        let tone = self.tone();
        let title = tone.title();
        let font = semibold(12.0);
        let galley = ui
            .painter()
            .layout_no_wrap(title.to_owned(), font.clone(), WHITE);
        let pill_height = 32.0;
        let pill_width = 24.0 + 4.5 * 2.0 + 8.0 + galley.size().x + 14.0;
        let pill_rect = egui::Rect::from_min_size(
            egui::pos2(
                content_left + content_width - pill_width,
                center_y - pill_height / 2.0,
            ),
            egui::vec2(pill_width, pill_height),
        );
        ui.painter().rect_filled(
            pill_rect,
            egui::CornerRadius::same(100),
            egui::Color32::from_white_alpha(26),
        );
        ui.painter().rect_stroke(
            pill_rect,
            egui::CornerRadius::same(100),
            egui::Stroke::new(1.0, egui::Color32::from_white_alpha(34)),
            egui::StrokeKind::Inside,
        );
        ui.painter().circle_filled(
            egui::pos2(pill_rect.left() + 15.0, center_y),
            4.5,
            tone.hero_dot(),
        );
        ui.painter().galley(
            egui::pos2(pill_rect.left() + 25.0, center_y - galley.size().y / 2.0),
            galley,
            WHITE,
        );
    }

    fn status_card(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            section_label(ui, "Estado");

            let tone = self.tone();
            let dot = tone.dot();
            let title = tone.title();
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                ui.painter().circle_filled(
                    rect.center(),
                    9.0,
                    egui::Color32::from_rgba_unmultiplied(dot.r(), dot.g(), dot.b(), 46),
                );
                ui.painter().circle_filled(rect.center(), 5.0, dot);
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new(title)
                        .font(bold(22.0))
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

            ui.add_space(16.0);
            divider(ui);
            ui.add_space(16.0);

            let running = self.server.is_some();
            let server = self
                .server
                .as_ref()
                .map(|server| server.local_addr().to_string())
                .unwrap_or_else(|| "—".to_string());
            let connections = if running {
                format!("{} · {} activas", self.stats.connections, self.stats.active)
            } else {
                "—".to_string()
            };
            let data = if running {
                format!(
                    "↓ {}   ↑ {}",
                    format_bytes(self.stats.bytes_down),
                    format_bytes(self.stats.bytes_up)
                )
            } else {
                "—".to_string()
            };
            let uptime = if running {
                format_uptime(self.stats.uptime)
            } else {
                "—".to_string()
            };

            let tile_width = (ui.available_width() - CARD_GAP) / 2.0;
            egui::Grid::new("metricas")
                .num_columns(2)
                .spacing([CARD_GAP, CARD_GAP])
                .show(ui, |ui| {
                    metric_tile(ui, "Servidor local", &server, tile_width);
                    metric_tile(ui, "Conexiones", &connections, tile_width);
                    ui.end_row();
                    metric_tile(ui, "Tráfico", &data, tile_width);
                    metric_tile(ui, "Tiempo activo", &uptime, tile_width);
                    ui.end_row();
                });

            ui.add_space(20.0);
            self.primary_button(ui);
            ui.add_space(10.0);
            self.quick_actions(ui);
        });
    }

    fn primary_button(&mut self, ui: &mut egui::Ui) {
        let running = self.server.is_some();
        let idle = self.busy.is_none();
        let (label, fill) = if running {
            ("Desconectar", RED)
        } else {
            ("Conectar", GREEN)
        };

        let button =
            egui::Button::new(egui::RichText::new(label).font(semibold(15.5)).color(WHITE))
                .fill(fill)
                .stroke(egui::Stroke::NONE)
                .corner_radius(15);

        let clicked = ui
            .add_enabled_ui(idle, |ui| {
                ui.add_sized([ui.available_width(), 50.0], button)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
            })
            .inner;

        if clicked {
            if running {
                self.stop();
            } else {
                self.start();
            }
        }
    }

    fn quick_actions(&mut self, ui: &mut egui::Ui) {
        let idle = self.busy.is_none();
        let gap = 10.0;
        let width = ((ui.available_width() - 2.0 * gap) / 3.0).max(60.0);

        ui.horizontal(|ui| {
            let probar = action_button("Probar", width);
            if ui
                .add_enabled(idle, probar)
                .on_hover_text("Comprueba DNS, TCP y credenciales contra el proxy UPR")
                .clicked()
            {
                self.probe();
            }

            ui.add_space(gap - ui.spacing().item_spacing.x);

            let portal = action_button("Portal", width);
            if ui
                .add_enabled(idle, portal)
                .on_hover_text("Inicia sesión en el portal cautivo del campus")
                .clicked()
            {
                self.portal_login();
            }

            ui.add_space(gap - ui.spacing().item_spacing.x);

            let intranet = action_button("Intranet", width);
            if ui
                .add_enabled(true, intranet)
                .on_hover_text("Abre la intranet de la UPR en el navegador")
                .clicked()
            {
                if let Err(error) = open_url(INTRANET_URL) {
                    self.fail(error);
                }
            }
        });
    }

    fn config_card(&mut self, ui: &mut egui::Ui) {
        let running = self.server.is_some();

        card(ui, |ui| {
            ui.label(
                egui::RichText::new("Configuración")
                    .font(bold(17.0))
                    .color(GREEN_DARK),
            );
            ui.add_space(2.0);
            ui.label(
                egui::RichText::new("Credenciales y servidor del proxy.")
                    .font(medium(12.0))
                    .color(GRAY),
            );

            if running {
                ui.add_space(14.0);
                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(0xFD, 0xF6, 0xE7))
                    .corner_radius(12)
                    .inner_margin(egui::Margin::symmetric(12, 9))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            egui::RichText::new(
                                "El proxy está activo. Deténlo para editar estos campos.",
                            )
                            .font(medium(11.5))
                            .color(egui::Color32::from_rgb(0x8A, 0x5D, 0x14)),
                        );
                    });
            }

            ui.add_space(18.0);
            ui.add_enabled_ui(!running, |ui| {
                section_label(ui, "Cuenta");
                ui.add_space(8.0);

                field_label(ui, "Usuario del portal");
                ui.add_sized(
                    [ui.available_width(), 38.0],
                    egui::TextEdit::singleline(&mut self.user)
                        .hint_text("usuario")
                        .margin(egui::Margin::symmetric(12, 9)),
                );

                ui.add_space(9.0);
                field_label(ui, "Contraseña");
                ui.horizontal(|ui| {
                    let button_width = 84.0;
                    let gap = ui.spacing().item_spacing.x;
                    ui.add_sized(
                        [ui.available_width() - button_width - gap, 38.0],
                        egui::TextEdit::singleline(&mut self.password)
                            .password(!self.show_password)
                            .hint_text("contraseña")
                            .margin(egui::Margin::symmetric(12, 9)),
                    );

                    let label = if self.show_password { "Ocultar" } else { "Ver" };
                    let toggle = egui::Button::new(
                        egui::RichText::new(label).font(semibold(12.0)).color(GREEN),
                    )
                    .fill(GREEN_SOFT)
                    .stroke(egui::Stroke::NONE)
                    .corner_radius(10);
                    if ui
                        .add_sized([button_width, 38.0], toggle)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.show_password = !self.show_password;
                    }
                });

                ui.add_space(12.0);
                let save = egui::Button::new(
                    egui::RichText::new("Guardar credenciales")
                        .font(semibold(12.5))
                        .color(GREEN_DARK),
                )
                .fill(GREEN_SOFT)
                .stroke(egui::Stroke::NONE)
                .corner_radius(12);
                let save_width = ui.available_width();
                if ui
                    .add_enabled(
                        self.busy.is_none(),
                        save.min_size(egui::vec2(save_width, 38.0)),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.save_credentials();
                }

                ui.add_space(18.0);
                divider(ui);
                ui.add_space(15.0);

                section_label(ui, "Servidor");
                ui.add_space(8.0);

                field_label(ui, "Proxy de la UPR");
                ui.horizontal(|ui| {
                    let gap = ui.spacing().item_spacing.x;
                    ui.add_sized(
                        [ui.available_width() - 100.0, 38.0],
                        egui::TextEdit::singleline(&mut self.upstream_host)
                            .hint_text("proxy.upr.edu.cu")
                            .margin(egui::Margin::symmetric(12, 9)),
                    );
                    ui.add_space(gap - ui.spacing().item_spacing.x);
                    ui.label(egui::RichText::new(":").font(medium(14.0)).color(GRAY));
                    ui.add_space(gap - ui.spacing().item_spacing.x);
                    ui.add_sized(
                        [64.0, 38.0],
                        egui::TextEdit::singleline(&mut self.upstream_port)
                            .margin(egui::Margin::symmetric(12, 9)),
                    );
                });

                ui.add_space(9.0);
                field_label(ui, "Puerto local del proxy");
                ui.add_sized(
                    [110.0, 38.0],
                    egui::TextEdit::singleline(&mut self.local_port)
                        .margin(egui::Margin::symmetric(12, 9)),
                );
            });
        });
    }

    fn system_card(&mut self, ui: &mut egui::Ui) {
        let mut new_autostart = self.autostart;
        let before = (
            self.use_system_proxy,
            self.portal_on_start,
            self.close_to_tray,
        );

        card(ui, |ui| {
            ui.label(
                egui::RichText::new("Sistema")
                    .font(bold(17.0))
                    .color(GREEN_DARK),
            );
            ui.add_space(2.0);
            ui.label(
                egui::RichText::new("Preferencias de la aplicación.")
                    .font(medium(12.0))
                    .color(GRAY),
            );
            ui.add_space(14.0);

            let mut autostart_on = self.autostart;
            if toggle_row(
                ui,
                &mut autostart_on,
                "Arrancar al iniciar sesión",
                "Abre la app sola al entrar en el escritorio",
            ) {
                new_autostart = autostart_on;
            }

            ui.add_space(4.0);
            toggle_row(
                ui,
                &mut self.use_system_proxy,
                "Configurar el proxy del sistema",
                "Apunta las apps del sistema al proxy local al conectar",
            );

            ui.add_space(4.0);
            toggle_row(
                ui,
                &mut self.portal_on_start,
                "Iniciar sesión en el portal al conectar",
                "Si el proxy no responde, autentica el portal (red 10.2.x.x)",
            );

            ui.add_space(4.0);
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
            self.portal_on_start,
            self.close_to_tray,
        );
        if after != before {
            self.save_prefs();
        }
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

    fn footer(&self, ui: &mut egui::Ui) {
        ui.add_space(18.0);
        ui.vertical_centered(|ui| {
            ui.label(
                egui::RichText::new("Idea y desarrollo: @storm2801")
                    .font(medium(10.5))
                    .color(GRAY),
            );
            ui.add_space(1.0);
            ui.label(
                egui::RichText::new(format!(
                    "UPR Proxy para escritorio · versión {}",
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
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.header(ui);
                        ui.add_space(-30.0);

                        let outer = ui.available_width();
                        let page_width = (outer.min(MAX_CONTENT) - 2.0 * PAGE_PAD).max(280.0);
                        let offset = ((outer - page_width) / 2.0).max(0.0);

                        ui.horizontal_top(|ui| {
                            ui.add_space(offset);
                            ui.vertical(|ui| {
                                ui.set_width(page_width);

                                if page_width >= TWO_COLUMNS_MIN {
                                    let columns_width = page_width - CARD_GAP;
                                    let left_width = columns_width * 0.45;
                                    let right_width = columns_width - left_width;
                                    ui.horizontal_top(|ui| {
                                        ui.vertical(|ui| {
                                            ui.set_width(left_width);
                                            self.status_card(ui);
                                            ui.add_space(14.0);
                                            self.system_card(ui);
                                        });
                                        ui.add_space(CARD_GAP);
                                        ui.vertical(|ui| {
                                            ui.set_width(right_width);
                                            self.config_card(ui);
                                        });
                                    });
                                } else {
                                    self.status_card(ui);
                                    ui.add_space(14.0);
                                    self.config_card(ui);
                                    ui.add_space(14.0);
                                    self.system_card(ui);
                                }

                                self.footer(ui);
                                ui.add_space(26.0);
                            });
                        });
                    });
            });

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
        if let Some(server) = self.server.take() {
            self.runtime.block_on(server.shutdown());
        }
        // Si por cualquier motivo el proxy del sistema seguía puesto, se quita.
        restore_system_proxy();
    }
}

/// Registra Inter en tres pesos reales. La fuente por defecto de egui solo
/// trae una variante fina, sin negrita.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let faces: [(&str, &[u8]); 4] = [
        (
            "inter-regular",
            include_bytes!("../assets/fonts/Inter-Regular.ttf"),
        ),
        (
            "inter-medium",
            include_bytes!("../assets/fonts/Inter-Medium.ttf"),
        ),
        (
            "inter-semibold",
            include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
        ),
        (
            "inter-bold",
            include_bytes!("../assets/fonts/Inter-Bold.ttf"),
        ),
    ];

    for (name, bytes) in faces {
        fonts
            .font_data
            .insert(name.to_owned(), egui::FontData::from_static(bytes).into());
    }

    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "inter-regular".to_owned());
    fonts.families.insert(
        FontFamily::Name("medium".into()),
        vec!["inter-medium".to_owned()],
    );
    fonts.families.insert(
        FontFamily::Name("semibold".into()),
        vec!["inter-semibold".to_owned()],
    );
    fonts.families.insert(
        FontFamily::Name("bold".into()),
        vec!["inter-bold".to_owned()],
    );

    ctx.set_fonts(fonts);
}

fn medium(size: f32) -> egui::FontId {
    egui::FontId::new(size, FontFamily::Name("medium".into()))
}

fn semibold(size: f32) -> egui::FontId {
    egui::FontId::new(size, FontFamily::Name("semibold".into()))
}

fn bold(size: f32) -> egui::FontId {
    egui::FontId::new(size, FontFamily::Name("bold".into()))
}

fn paint_gradient(
    painter: &egui::Painter,
    rect: egui::Rect,
    left: egui::Color32,
    right: egui::Color32,
) {
    let mut mesh = egui::epaint::Mesh::default();
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::NONE
        .fill(WHITE)
        .corner_radius(18)
        .inner_margin(egui::Margin::same(20))
        .stroke(egui::Stroke::new(1.0, BORDER))
        .shadow(egui::epaint::Shadow {
            offset: [0, 5],
            blur: 18,
            spread: 0,
            color: egui::Color32::from_black_alpha(14),
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

fn section_label(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .font(semibold(10.5))
            .color(GRAY_LIGHT)
            .extra_letter_spacing(1.1),
    );
}

fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(medium(11.5)).color(GRAY));
    ui.add_space(2.0);
}

fn divider(ui: &mut egui::Ui) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0, BORDER);
}

fn metric_tile(ui: &mut egui::Ui, label: &str, value: &str, width: f32) {
    egui::Frame::NONE
        .fill(egui::Color32::from_rgb(0xF6, 0xFA, 0xF7))
        .corner_radius(13)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_min_width((width - 24.0).max(40.0));
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(label.to_uppercase())
                        .font(semibold(9.0))
                        .color(GRAY_LIGHT)
                        .extra_letter_spacing(0.6),
                );
                ui.add_space(2.0);
                ui.label(egui::RichText::new(value).font(semibold(13.5)).color(TEXT));
            });
        });
}

/// Interruptor con etiqueta y explicación. Devuelve `true` si cambió.
fn toggle_row(ui: &mut egui::Ui, value: &mut bool, label: &str, hint: &str) -> bool {
    let mut changed = false;

    ui.horizontal(|ui| {
        let (rect, response) = ui.allocate_exact_size(egui::vec2(40.0, 22.0), egui::Sense::click());

        let t = ui.ctx().animate_bool(response.id.with("estado"), *value);
        let track = rect.shrink2(egui::vec2(0.0, 2.0));
        let off = egui::Color32::from_rgb(0xD5, 0xE1, 0xD9);
        ui.painter().rect_filled(
            track,
            egui::CornerRadius::same(10),
            mix_color(off, GREEN, t),
        );

        let radius = 8.0;
        let knob_x = egui::lerp(
            (track.left() + radius + 2.0)..=(track.right() - radius - 2.0),
            t,
        );
        ui.painter()
            .circle_filled(egui::pos2(knob_x, track.center().y), radius, WHITE);

        ui.add_space(4.0);
        ui.vertical(|ui| {
            let label_response = ui.add(
                egui::Label::new(egui::RichText::new(label).font(medium(12.5)).color(TEXT))
                    .sense(egui::Sense::click()),
            );
            ui.label(
                egui::RichText::new(hint)
                    .font(medium(10.5))
                    .color(GRAY_LIGHT),
            );

            if response.clicked() || label_response.clicked() {
                *value = !*value;
                changed = true;
                ui.ctx().request_repaint();
            }
        });
    });

    changed
}

fn mix_color(from: egui::Color32, to: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    let blend = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    egui::Color32::from_rgb(
        blend(from.r(), to.r()),
        blend(from.g(), to.g()),
        blend(from.b(), to.b()),
    )
}

fn action_button(label: &str, width: f32) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(label)
            .font(semibold(12.5))
            .color(GREEN_DARK),
    )
    .fill(GREEN_SOFT)
    .stroke(egui::Stroke::new(
        1.0,
        egui::Color32::from_rgb(0xDD, 0xEE, 0xE4),
    ))
    .corner_radius(12)
    .min_size(egui::vec2(width, 38.0))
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

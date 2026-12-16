#[cfg(debug_assertions)]
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use eframe::egui::{self, ViewportCommand};
use upr_proxy_core::{
    Config, Credentials, PortalOutcome, ProbeResult, ProxyServer, ProxyStats, RunningServer,
    autostart, creds, network, portal, probe, sysproxy,
};

mod icon;
mod tray;

use tray::TrayAction;

const DEFAULT_HOST: &str = "proxy.upr.edu.cu";
const DEFAULT_PORT: &str = "8080";
const DEFAULT_LOCAL_PORT: &str = "8081";
const INTRANET_URL: &str = "http://intranet.upr.edu.cu/";

// Paleta basada en la app móvil de UPR Proxy.
const GREEN_DARK: egui::Color32 = egui::Color32::from_rgb(0x14, 0x5A, 0x32);
const GREEN: egui::Color32 = egui::Color32::from_rgb(0x1E, 0x7D, 0x44);
const GREEN_BRIGHT: egui::Color32 = egui::Color32::from_rgb(0x2E, 0x9E, 0x52);
const GREEN_SOFT: egui::Color32 = egui::Color32::from_rgb(0xE9, 0xF4, 0xED);
const BORDER: egui::Color32 = egui::Color32::from_rgb(0xCF, 0xE4, 0xD6);
const BG: egui::Color32 = egui::Color32::from_rgb(0xF3, 0xF7, 0xF4);
const WHITE: egui::Color32 = egui::Color32::WHITE;
const TEXT: egui::Color32 = egui::Color32::from_rgb(0x1D, 0x2B, 0x22);
const GRAY: egui::Color32 = egui::Color32::from_rgb(0x5F, 0x6E, 0x65);
const RED: egui::Color32 = egui::Color32::from_rgb(0xC0, 0x39, 0x2B);
const AMBER: egui::Color32 = egui::Color32::from_rgb(0xD9, 0x94, 0x1A);

fn main() -> eframe::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([600.0, 760.0])
            .with_min_inner_size([460.0, 560.0])
            .with_icon(icon::window_icon())
            .with_title("UPR Proxy"),
        ..Default::default()
    };

    eframe::run_native(
        "UPR Proxy",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

enum Message {
    Probe(ProbeResult),
    Portal(PortalOutcome),
    Saved(Result<(), String>),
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
    show_config: bool,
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
    #[cfg(debug_assertions)]
    screenshot_path: Option<PathBuf>,
    #[cfg(debug_assertions)]
    screenshot_taken: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_theme(egui::ThemePreference::Light);
        cc.egui_ctx.all_styles_mut(|style| {
            style.spacing.item_spacing = egui::vec2(8.0, 7.0);
            style.spacing.button_padding = egui::vec2(14.0, 8.0);
            style.visuals.panel_fill = BG;
            style.visuals.override_text_color = Some(TEXT);
            style.visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(10);
            style.visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(10);
            style.visuals.widgets.active.corner_radius = egui::CornerRadius::same(10);
            style.visuals.selection.bg_fill = GREEN_SOFT;
            style.visuals.selection.stroke = egui::Stroke::new(1.0, GREEN);
            style.visuals.extreme_bg_color = egui::Color32::from_rgb(0xF7, 0xFA, 0xF8);
            style.visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, BORDER);
            style.visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, GREEN_BRIGHT);
            style.visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, GREEN);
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

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("no se pudo crear el runtime de tokio");

        let app = Self {
            runtime,
            tx,
            rx,
            user,
            password,
            show_password: false,
            upstream_host: DEFAULT_HOST.to_string(),
            upstream_port: DEFAULT_PORT.to_string(),
            local_port: DEFAULT_LOCAL_PORT.to_string(),
            server: None,
            stats: ProxyStats::default(),
            use_system_proxy: true,
            portal_on_start: false,
            show_config: true,
            system_proxy_on: false,
            busy: None,
            status: "Pulsa Conectar para empezar.".to_string(),
            status_is_error: false,
            logo,
            tray: None,
            tray_ready: false,
            autostart: autostart::is_enabled().unwrap_or(false),
            close_to_tray: true,
            quitting: false,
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

        match self.runtime.block_on(ProxyServer::new(config).start()) {
            Ok(server) => {
                let local_addr = server.local_addr();
                self.stats = server.stats();
                self.server = Some(server);

                if self.use_system_proxy {
                    match sysproxy::enable(local_addr) {
                        Ok(()) => {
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
                            return;
                        }
                    }
                } else {
                    self.status = format!("Escuchando en http://{local_addr}.");
                    self.status_is_error = false;
                }

                if self.portal_on_start {
                    self.portal_login();
                }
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
                Ok(()) => self.system_proxy_on = false,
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
            }
        }
    }

    fn status_visual(&self) -> (egui::Color32, &'static str) {
        if self.busy.is_some() {
            (AMBER, "Conectando…")
        } else if self.server.is_some() {
            (GREEN_BRIGHT, "Conectado")
        } else if self.status_is_error {
            (RED, "Sin conexión")
        } else {
            (GRAY, "Desconectado")
        }
    }

    fn header(&self, ui: &mut egui::Ui) {
        egui::Frame::NONE
            .fill(GREEN_DARK)
            .inner_margin(egui::Margin {
                left: 18,
                right: 18,
                top: 20,
                bottom: 36,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    egui::Frame::NONE
                        .fill(WHITE)
                        .corner_radius(14)
                        .inner_margin(egui::Margin::same(5))
                        .show(ui, |ui| {
                            ui.add(egui::Image::new(egui::load::SizedTexture::new(
                                self.logo.id(),
                                egui::vec2(34.0, 34.0),
                            )));
                        });

                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("UPR Proxy")
                                .size(22.0)
                                .strong()
                                .color(WHITE),
                        );
                        ui.label(
                            egui::RichText::new("Universidad de Pinar del Río")
                                .size(12.0)
                                .color(egui::Color32::from_rgb(0xC8, 0xE6, 0xD4)),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        egui::Frame::NONE
                            .fill(egui::Color32::from_white_alpha(28))
                            .corner_radius(10)
                            .inner_margin(egui::Margin::symmetric(9, 5))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new("ESCRITORIO")
                                        .size(9.0)
                                        .strong()
                                        .color(WHITE),
                                );
                            });
                    });
                });
            });
    }

    fn status_card(&self, ui: &mut egui::Ui) {
        egui::Frame::NONE
            .fill(WHITE)
            .corner_radius(20)
            .inner_margin(egui::Margin::same(16))
            .stroke(egui::Stroke::new(1.0, BORDER))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("ESTADO")
                        .size(10.0)
                        .strong()
                        .color(GREEN),
                );

                ui.add_space(4.0);
                let (dot, title) = self.status_visual();
                ui.horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), 6.0, dot);
                    ui.add_space(2.0);
                    ui.label(
                        egui::RichText::new(title)
                            .size(18.0)
                            .strong()
                            .color(GREEN_DARK),
                    );
                    if self.busy.is_some() {
                        ui.add(egui::Spinner::new().size(16.0).color(GREEN));
                    }
                });
                ui.label(
                    egui::RichText::new(&self.status)
                        .size(12.0)
                        .color(if self.status_is_error { RED } else { GRAY }),
                );

                ui.add_space(12.0);
                let tile_width = (ui.available_width() - 8.0) / 2.0;
                let server = self
                    .server
                    .as_ref()
                    .map(|server| format!("http://{}", server.local_addr()))
                    .unwrap_or_else(|| "—".to_string());
                let connections = format!("{} ({})", self.stats.connections, self.stats.active);
                let data = format!(
                    "{} / {}",
                    format_bytes(self.stats.bytes_down),
                    format_bytes(self.stats.bytes_up)
                );

                egui::Grid::new("metricas")
                    .num_columns(2)
                    .spacing([8.0, 8.0])
                    .show(ui, |ui| {
                        metric_tile(ui, "SERVIDOR", &server, tile_width);
                        metric_tile(ui, "CONEXIONES (ACTIVAS)", &connections, tile_width);
                        ui.end_row();
                        metric_tile(ui, "DATOS (BAJADA/SUBIDA)", &data, tile_width);
                        metric_tile(
                            ui,
                            "TIEMPO ACTIVO",
                            &format_uptime(self.stats.uptime),
                            tile_width,
                        );
                        ui.end_row();
                    });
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

        let button = egui::Button::new(egui::RichText::new(label).size(16.0).strong().color(WHITE))
            .fill(fill)
            .corner_radius(24);

        let clicked = ui
            .add_enabled_ui(idle, |ui| {
                ui.add_sized([ui.available_width(), 48.0], button).clicked()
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
        let running = self.server.is_some();
        let width = (ui.available_width() - 16.0) / 3.0;

        ui.horizontal(|ui| {
            let probar = action_button("Probar", width);
            if ui.add_enabled(idle, probar).clicked() {
                self.probe();
            }

            let portal = action_button("Portal", width);
            if ui.add_enabled(idle && !running, portal).clicked() {
                self.portal_login();
            }

            let intranet = action_button("Intranet", width);
            if ui.add_enabled(true, intranet).clicked() {
                if let Err(error) = open_url(INTRANET_URL) {
                    self.fail(error);
                }
            }
        });
    }

    fn config_card(&mut self, ui: &mut egui::Ui) {
        egui::Frame::NONE
            .fill(WHITE)
            .corner_radius(20)
            .inner_margin(egui::Margin::same(16))
            .stroke(egui::Stroke::new(1.0, BORDER))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Configuración")
                            .size(15.0)
                            .strong()
                            .color(GREEN_DARK),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = if self.show_config {
                            "Ocultar"
                        } else {
                            "Mostrar"
                        };
                        let toggle = egui::Button::new(
                            egui::RichText::new(label).size(11.0).strong().color(GREEN),
                        )
                        .fill(GREEN_SOFT)
                        .corner_radius(10);
                        if ui.add(toggle).clicked() {
                            self.show_config = !self.show_config;
                        }
                    });
                });

                if self.show_config {
                    ui.add_space(6.0);
                    ui.label(field_label("Usuario"));
                    ui.add_sized(
                        [ui.available_width(), 30.0],
                        egui::TextEdit::singleline(&mut self.user)
                            .hint_text("usuario del portal")
                            .margin(egui::Margin::symmetric(10, 6)),
                    );

                    ui.add_space(4.0);
                    ui.label(field_label("Contraseña"));
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [ui.available_width() - 96.0, 30.0],
                            egui::TextEdit::singleline(&mut self.password)
                                .password(!self.show_password)
                                .margin(egui::Margin::symmetric(10, 6)),
                        );
                        ui.checkbox(&mut self.show_password, "Mostrar");
                    });

                    ui.add_space(4.0);
                    ui.label(field_label("Proxy de la UPR"));
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [ui.available_width() - 110.0, 30.0],
                            egui::TextEdit::singleline(&mut self.upstream_host)
                                .margin(egui::Margin::symmetric(10, 6)),
                        );
                        ui.label(":");
                        ui.add_sized(
                            [70.0, 30.0],
                            egui::TextEdit::singleline(&mut self.upstream_port)
                                .margin(egui::Margin::symmetric(10, 6)),
                        );
                    });

                    ui.add_space(4.0);
                    ui.label(field_label("Puerto local del proxy"));
                    ui.add_sized(
                        [110.0, 30.0],
                        egui::TextEdit::singleline(&mut self.local_port)
                            .margin(egui::Margin::symmetric(10, 6)),
                    );

                    ui.add_space(10.0);
                    ui.checkbox(
                        &mut self.use_system_proxy,
                        "Configurar el proxy del sistema al conectar",
                    );
                    ui.checkbox(
                        &mut self.portal_on_start,
                        "Iniciar sesión en el portal al conectar",
                    );

                    ui.add_space(10.0);
                    self.system_options(ui);

                    ui.add_space(10.0);
                    let save = egui::Button::new(
                        egui::RichText::new("Guardar credenciales")
                            .size(13.0)
                            .color(GREEN_DARK),
                    )
                    .fill(GREEN_SOFT)
                    .corner_radius(12);
                    if ui.add_enabled(self.busy.is_none(), save).clicked() {
                        self.save_credentials();
                    }
                }
            });
    }

    fn system_options(&mut self, ui: &mut egui::Ui) {
        let mut autostart_on = self.autostart;
        if ui
            .checkbox(&mut autostart_on, "Arrancar al iniciar sesión")
            .changed()
        {
            let result = if autostart_on {
                autostart::enable()
            } else {
                autostart::disable()
            };

            match result {
                Ok(()) => {
                    self.autostart = autostart_on;
                    self.status = if autostart_on {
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

        ui.checkbox(&mut self.close_to_tray, "Cerrar la ventana a la bandeja");
    }

    fn init_tray(&mut self) {
        if self.tray_ready {
            return;
        }
        self.tray_ready = true;
        self.tray = tray::Tray::new();
        match &self.tray {
            Some(tray) => {
                tray.set_running(self.server.is_some());
                tracing::info!("icono de bandeja listo");
            }
            None => tracing::warn!("no se pudo crear el icono de bandeja"),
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
        self.tray = None;
    }

    fn footer(&self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.vertical_centered(|ui| {
            ui.label(
                egui::RichText::new(format!("Versión {}", env!("CARGO_PKG_VERSION")))
                    .size(10.0)
                    .color(GRAY),
            );
            ui.label(
                egui::RichText::new("Idea y desarrollo: @storm2801")
                    .size(10.0)
                    .color(GRAY),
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

        self.init_tray();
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
                        ui.add_space(-22.0);
                        egui::Frame::NONE
                            .inner_margin(egui::Margin::symmetric(16, 0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                self.status_card(ui);
                                ui.add_space(12.0);
                                self.primary_button(ui);
                                ui.add_space(10.0);
                                self.quick_actions(ui);
                                ui.add_space(14.0);
                                self.config_card(ui);
                                self.footer(ui);
                                ui.add_space(16.0);
                            });
                    });
            });

        if self.busy.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(120));
        } else if self.tray.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        } else if self.server.is_some() {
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

        if self.system_proxy_on {
            let _ = sysproxy::disable();
        }
    }
}

fn field_label(text: &str) -> egui::RichText {
    egui::RichText::new(text).size(11.0).strong().color(GRAY)
}

fn action_button(label: &str, width: f32) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(label)
            .size(13.0)
            .strong()
            .color(GREEN_DARK),
    )
    .fill(GREEN_SOFT)
    .corner_radius(12)
    .min_size(egui::vec2(width, 38.0))
}

fn metric_tile(ui: &mut egui::Ui, label: &str, value: &str, width: f32) {
    egui::Frame::NONE
        .fill(GREEN_SOFT)
        .corner_radius(12)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_min_width((width - 20.0).max(40.0));
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(label).size(9.0).strong().color(GRAY));
                ui.label(egui::RichText::new(value).size(13.0).strong().color(TEXT));
            });
        });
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

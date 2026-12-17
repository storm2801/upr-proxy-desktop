// En Windows la app es gráfica: sin este atributo se abre además una consola.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(debug_assertions)]
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use eframe::egui::{self, ViewportCommand};
use upr_proxy_app::{AppCore, CoreOptions, Tone as CoreTone};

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

/// Si la app se cierra de golpe, el proxy del sistema no puede quedarse puesto:
/// dejaría al equipo sin red. El enganche de pánico lo restaura.
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        upr_proxy_app::restore_system_proxy();
        previous(info);
    }));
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

struct App {
    core: AppCore,
    show_password: bool,
    /// Momento del último «copiado» de la dirección local, para el aviso breve.
    copied_at: Option<std::time::Instant>,
    /// Visor de registro abierto.
    show_logs: bool,
    /// Momento del último «copiado» del registro, para el aviso breve.
    log_copied_at: Option<std::time::Instant>,
    logo: egui::TextureHandle,
    tray: Option<tray::Tray>,
    tray_ready: bool,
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

        let mut core = AppCore::new(CoreOptions {
            hidden: args.hidden,
            skip_prefs_save: cfg!(debug_assertions)
                && std::env::var_os("UPR_PROXY_AUTOSTART").is_some(),
        });

        // Atajo de depuración para capturas: arranca contra un upstream local
        // sin tocar el proxy del sistema.
        #[cfg(debug_assertions)]
        if std::env::var_os("UPR_PROXY_AUTOSTART").is_some() {
            core.use_system_proxy = false;
            core.upstream_host = "127.0.0.1".to_string();
            core.upstream_port = "18080".to_string();
            core.user = "alumno".to_string();
            core.password = "s3cr3t".to_string();
            core.start();
        }

        // El arranque automático deja la app en la bandeja con el proxy ya en
        // marcha: para eso se configura, no para abrir una ventana al entrar.
        if args.hidden {
            core.start();
        }

        Self {
            core,
            show_password: false,
            copied_at: None,
            show_logs: cfg!(debug_assertions) && std::env::var_os("UPR_PROXY_SHOW_LOGS").is_some(),
            log_copied_at: None,
            logo,
            tray: None,
            tray_ready: false,
            #[cfg(debug_assertions)]
            screenshot_path: std::env::var_os("UPR_PROXY_SCREENSHOT").map(PathBuf::from),
            #[cfg(debug_assertions)]
            screenshot_start: std::time::Instant::now(),
            #[cfg(debug_assertions)]
            screenshot_taken: false,
        }
    }

    /// Aspecto del estado actual, para la paleta de egui.
    fn tone(&self) -> Tone {
        match self.core.tone() {
            CoreTone::Busy => Tone::Busy,
            CoreTone::Running => Tone::Running,
            CoreTone::Warning => Tone::Warning,
            CoreTone::Error => Tone::Error,
            CoreTone::Idle => Tone::Idle,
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
                self.core.busy.is_some(),
            );
        } else {
            status_dot(
                ui,
                egui::pos2(pill_rect.left() + 15.0, center_y),
                4.5,
                tone.hero_dot(),
                self.core.busy.is_some(),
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
                        status_dot(ui, rect.center(), 7.0, tone.dot(), self.core.busy.is_some());
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new(tone.title())
                                .font(bold(23.0))
                                .color(tone.text()),
                        );
                        if self.core.busy.is_some() {
                            ui.add(egui::Spinner::new().size(16.0).color(GREEN));
                        }
                    });

                    ui.add_space(3.0);
                    ui.label(
                        egui::RichText::new(&self.core.status)
                            .font(medium(12.5))
                            .color(if self.core.status_is_error { RED } else { GRAY }),
                    );

                    if self.core.is_running() {
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            let (text, fg, bg) = if self.core.system_proxy_on {
                                ("Proxy del sistema activo", GREEN_DARK, WHITE)
                            } else if self.core.use_system_proxy {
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

            let running = self.core.is_running();
            let server_addr = self.core.local_addr().map(|addr| addr.to_string());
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
                self.core.stats.connections.to_string()
            } else {
                "—".to_string()
            };
            let connections_detail = if running {
                Some(format!("{} activas", self.core.stats.active))
            } else {
                None
            };
            let down = if running {
                format!("↓ {}", format_bytes(self.core.stats.bytes_down))
            } else {
                "—".to_string()
            };
            let up = if running {
                format!("↑ {}", format_bytes(self.core.stats.bytes_up))
            } else {
                "—".to_string()
            };
            let uptime = if running {
                format_uptime(self.core.stats.uptime)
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
                            ui.ctx().copy_text(format!("http://{addr}"));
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
                self.core.busy.is_none(),
            );
            if response.clicked() {
                if running {
                    self.core.stop();
                } else {
                    self.core.start();
                }
            }

            ui.add_space(10.0);
            self.quick_actions(ui);
        });
    }

    fn quick_actions(&mut self, ui: &mut egui::Ui) {
        let idle = self.core.busy.is_none();
        let gap = 8.0;
        let width = ((ui.available_width() - gap) / 2.0).max(60.0);

        ui.horizontal(|ui| {
            let probe = soft_button_icon(ui, width, 40.0, "Probar", Icon::Pulse, idle)
                .on_hover_text("Comprueba DNS, TCP y credenciales contra el proxy UPR");
            if probe.clicked() {
                self.core.probe();
            }

            let portal = soft_button_icon(ui, width, 40.0, "Portal", Icon::Login, idle)
                .on_hover_text("Inicia sesión en el portal cautivo del campus");
            if portal.clicked() {
                self.core.portal_login();
            }
        });

        ui.add_space(gap);
        ui.horizontal(|ui| {
            let intranet = soft_button_icon(ui, width, 40.0, "Intranet", Icon::Globe, true)
                .on_hover_text("Abre la intranet de la UPR en el navegador");
            if intranet.clicked() {
                if let Err(error) = open_url(INTRANET_URL) {
                    self.core.fail(error);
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
        let running = self.core.is_running();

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
                    &mut self.core.user,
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
                        &mut self.core.password,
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
                    self.core.busy.is_none(),
                )
                .clicked()
                {
                    self.core.save_credentials();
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
        let running = self.core.is_running();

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
                        &mut self.core.upstream_host,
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
                        &mut self.core.upstream_port,
                        "8080",
                        false,
                    );
                });
            });
        });
    }

    fn system_card(&mut self, ui: &mut egui::Ui) {
        let mut new_autostart = self.core.autostart;
        let before = (
            self.core.use_system_proxy,
            self.core.portal_on_start,
            self.core.close_to_tray,
        );

        card(ui, |ui| {
            card_header(
                ui,
                Icon::Sliders,
                "Sistema",
                "Arranque y preferencias de la app",
            );
            ui.add_space(10.0);

            let mut autostart_on = self.core.autostart;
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
                &mut self.core.use_system_proxy,
                "Configurar el proxy del sistema",
                "Apunta las apps del sistema al proxy local al conectar",
            );

            toggle_row(
                ui,
                &mut self.core.portal_on_start,
                "Iniciar sesión en el portal al conectar",
                "Si el proxy no responde, autentica el portal (red 10.2.x.x)",
            );

            toggle_row(
                ui,
                &mut self.core.close_to_tray,
                "Cerrar la ventana a la bandeja",
                "El proxy sigue activo en segundo plano",
            );
        });

        if new_autostart != self.core.autostart {
            self.core.apply_autostart(new_autostart);
        }

        let after = (
            self.core.use_system_proxy,
            self.core.portal_on_start,
            self.core.close_to_tray,
        );
        if after != before {
            self.core.save_prefs();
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

    fn init_tray(&mut self, ctx: &egui::Context) {
        if self.tray_ready {
            return;
        }
        self.tray_ready = true;

        match tray::Tray::new() {
            Some(tray) => {
                tray.set_running(self.core.is_running());
                tray.listen(ctx.clone());
                self.tray = Some(tray);
                tracing::info!("icono de bandeja listo");
            }
            None => {
                tracing::warn!("no se pudo crear el icono de bandeja");
                // Sin bandeja, una ventana oculta dejaría la app inalcanzable.
                if self.core.started_hidden {
                    self.core.started_hidden = false;
                    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    self.core.fail(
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
                    if self.core.is_running() {
                        self.core.stop();
                    } else {
                        self.core.start();
                    }
                }
                TrayAction::Portal => self.core.portal_login(),
                TrayAction::Quit => {
                    self.core.quitting = true;
                    self.core.shutdown();
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }

        if let Some(tray) = &self.tray {
            tray.set_running(self.core.is_running());
        }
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
                    ctx.copy_text(lines.join("\n"));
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
                                    .wrap(),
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
        self.core.poll();

        if self.core.pending_quit && !self.core.quitting {
            self.core.quitting = true;
            self.core.shutdown();
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }

        self.init_tray(ui.ctx());
        self.handle_tray(ui.ctx());

        if ui.ctx().input(|input| input.viewport().close_requested())
            && !self.core.quitting
            && self.core.close_to_tray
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
        if self.core.busy.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(120));
        } else if self.core.is_running() {
            // Las métricas se actualizan cada segundo; no hace falta más.
            ui.ctx().request_repaint_after(Duration::from_millis(1000));
        }

        #[cfg(debug_assertions)]
        self.capture_screenshot(ui.ctx());
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.core.shutdown();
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

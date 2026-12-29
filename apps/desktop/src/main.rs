// En Windows la app es gráfica: sin este atributo se abre además una consola.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::cell::RefCell;
#[cfg(not(target_os = "windows"))]
use std::process::Command;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{CloseRequestResponse, ComponentHandle, ModelRc, SharedString, VecModel};
use upr_proxy_app::{AppCore, CoreOptions};
use upr_proxy_core::guidance;

mod logging;

slint::include_modules!();

const INTRANET_URL: &str = "http://intranet.upr.edu.cu/";
const REPO_URL: &str = "https://github.com/storm2801/upr-proxy-desktop";
const FAQ_URL: &str = "https://github.com/storm2801/upr-proxy-desktop/blob/main/docs/FAQ.md";
const HECTOR_URL: &str = "https://github.com/storm2801";
const MARCEL_URL: &str = "https://github.com/m4rc3lex";
// Perfil de Marcel pendiente de confirmar: mientras esté vacío, su botón de
// LinkedIn queda visible pero atenuado y deshabilitado.
const HECTOR_LINKEDIN_URL: &str =
    "https://www.linkedin.com/in/h%C3%A9ctor-manuel-guti%C3%A9rrez-vald%C3%A9s-857139430/";
const MARCEL_LINKEDIN_URL: &str = "";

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

fn platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "macOS"
    } else if cfg!(target_os = "windows") {
        "Windows"
    } else {
        "Linux"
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

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn run_capture_role() -> Option<i32> {
    use upr_proxy_core::tunnel::{HELPER_FLAG, WATCHDOG_FLAG};
    let raw: Vec<String> = std::env::args().collect();
    if let Some(position) = raw.iter().position(|argument| argument == HELPER_FLAG) {
        let Some(port) = raw
            .get(position + 1)
            .and_then(|value| value.parse::<u16>().ok())
        else {
            return Some(2);
        };
        let Some(token) = raw.get(position + 2) else {
            return Some(2);
        };
        return Some(upr_proxy_core::tunnel::run_helper_cli(port, token));
    }
    if let Some(position) = raw.iter().position(|argument| argument == WATCHDOG_FLAG) {
        let Some(spec) = raw.get(position + 1) else {
            return Some(2);
        };
        return Some(upr_proxy_core::tunnel::run_watchdog_cli(spec));
    }
    None
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn run_capture_role() -> Option<i32> {
    None
}

fn main() -> Result<(), slint::PlatformError> {
    if let Some(code) = run_capture_role() {
        std::process::exit(code);
    }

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

    let mut core = AppCore::new(CoreOptions {
        hidden: args.hidden,
        skip_prefs_save: cfg!(debug_assertions)
            && std::env::var_os("UPR_PROXY_AUTOSTART").is_some(),
    });

    // Atajo de depuración para capturas: arranca contra un upstream local
    // sin tocar el proxy del sistema. Después de conectar deja visibles los
    // valores públicos de la UPR para que la captura refleje el uso real.
    #[cfg(debug_assertions)]
    if std::env::var_os("UPR_PROXY_AUTOSTART").is_some() {
        core.use_system_proxy = false;
        core.upstream_host = "127.0.0.1".to_string();
        core.upstream_port = "18080".to_string();
        core.user = "alumno".to_string();
        core.password = "s3cr3t".to_string();
        core.transparent_proxy = false;
        core.start();
        core.upstream_host = "proxy.upr.edu.cu".to_string();
        core.upstream_port = "8080".to_string();
        core.user.clear();
        core.password.clear();
    }

    // El arranque automático deja la app en la bandeja con el proxy ya en
    // marcha: para eso se configura, no para abrir una ventana al entrar.
    if args.hidden {
        core.start();
    }

    let window = AppWindow::new()?;
    let tray = Rc::new(AppTray::new()?);
    // En macOS `title` se dibuja como texto junto al icono; se deja vacío para
    // mostrar solo el logo. En Linux identifica la bandeja para el escritorio.
    #[cfg(not(target_os = "macos"))]
    tray.set_tray_title("UPR Proxy".into());
    window.global::<Theme>().set_light(core.light_mode);
    let core = Rc::new(RefCell::new(core));

    let ui = window.global::<UiState>();
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    ui.set_platform(platform().into());
    ui.set_show_transparent_proxy(true);
    {
        let core = core.borrow();
        ui.set_user(core.user.clone().into());
        ui.set_password(core.password.clone().into());
        ui.set_password_mask(mask_password(&core.password).into());
        ui.set_upstream_host(core.upstream_host.clone().into());
        ui.set_upstream_port(core.upstream_port.clone().into());
        ui.set_use_system_proxy(core.use_system_proxy);
        ui.set_transparent_proxy(core.transparent_proxy);
        ui.set_portal_on_start(core.portal_on_start);
        ui.set_close_to_tray(core.close_to_tray);
        ui.set_autostart(core.autostart);
        ui.set_reduce_motion(core.reduce_motion);
    }
    #[cfg(debug_assertions)]
    if std::env::var_os("UPR_PROXY_SHOW_LOGS").is_some() {
        ui.set_logs_open(true);
    }
    #[cfg(debug_assertions)]
    if std::env::var_os("UPR_PROXY_SHOW_ABOUT").is_some() {
        ui.set_about_open(true);
    }
    ui.set_hector_linkedin_ready(!HECTOR_LINKEDIN_URL.is_empty());
    ui.set_marcel_linkedin_ready(!MARCEL_LINKEDIN_URL.is_empty());
    #[cfg(debug_assertions)]
    if std::env::var_os("UPR_PROXY_LIGHT").is_some() {
        window.global::<Theme>().set_light(true);
    }

    let log_model = Rc::new(VecModel::<SharedString>::from(Vec::<SharedString>::new()));
    ui.set_log_lines(ModelRc::from(log_model.clone()));
    let last_log_len = Rc::new(RefCell::new(0usize));

    let log_copied_at = Rc::new(RefCell::new(None::<Instant>));

    /// Copia lo escrito en la interfaz al núcleo antes de una operación.
    fn pull_config(window: &AppWindow, core: &mut AppCore) {
        let ui = window.global::<UiState>();
        core.user = ui.get_user().to_string();
        core.password = ui.get_password().to_string();
        core.upstream_host = ui.get_upstream_host().to_string();
        core.upstream_port = ui.get_upstream_port().to_string();
    }

    fn pull_prefs(window: &AppWindow, core: &mut AppCore) {
        let ui = window.global::<UiState>();
        core.use_system_proxy = ui.get_use_system_proxy();
        core.transparent_proxy = ui.get_transparent_proxy();
        core.portal_on_start = ui.get_portal_on_start();
        core.close_to_tray = ui.get_close_to_tray();
        core.reduce_motion = ui.get_reduce_motion();
    }

    fn sync(window: &AppWindow, tray: &AppTray, core: &AppCore) {
        let ui = window.global::<UiState>();
        ui.set_running(core.is_running());
        ui.set_busy(core.busy.is_some());
        ui.set_tone(
            match core.tone() {
                upr_proxy_app::Tone::Busy => "busy",
                upr_proxy_app::Tone::Running => "running",
                upr_proxy_app::Tone::Warning => "warning",
                upr_proxy_app::Tone::Error => "error",
                upr_proxy_app::Tone::Idle => "idle",
            }
            .into(),
        );
        ui.set_title(core.tone().title().into());
        ui.set_status(core.status.clone().into());
        ui.set_status_error(core.status_is_error);
        ui.set_system_proxy_on(core.system_proxy_on);
        ui.set_autostart(core.autostart);
        ui.set_requests(core.stats.connections as i32);
        ui.set_bytes(format_bytes(core.stats.bytes_up + core.stats.bytes_down).into());
        ui.set_uptime(format_uptime(core.stats.uptime).into());
        // Las animaciones ambientales se pausan con la ventana oculta, minimizada
        // o cuando el usuario pide movimiento reducido.
        let animations_active =
            window.window().is_visible() && !window.window().is_minimized() && !core.reduce_motion;
        if ui.get_animations_active() != animations_active {
            ui.set_animations_active(animations_active);
        }
        if ui.get_reduce_motion() != core.reduce_motion {
            ui.set_reduce_motion(core.reduce_motion);
        }
        tray.set_running(core.is_running());

        let update = &core.update;
        ui.set_update_open(update.modal_open);
        ui.set_update_title(update.title().into());
        ui.set_update_mandatory(update.mandatory());
        ui.set_update_phase(update.phase.key().into());
        ui.set_update_progress(update.progress);
        ui.set_update_status(update.status.clone().into());
        ui.set_update_status_error(update.status_error);
        ui.set_update_primary_label(update.primary_label().into());
        ui.set_update_later_label(update.later_label().into());
        ui.set_about_update_status(update.about_status.clone().into());
        ui.set_about_update_error(update.about_error);
        ui.set_about_update_checking(update.checking);
        ui.set_install_notice(update.install_notice.clone().into());

        let (version, date, notes, size) = match &update.available {
            Some(available) => {
                let date = available
                    .published_at
                    .split('T')
                    .next()
                    .unwrap_or(&available.published_at)
                    .to_string();
                let size = match &available.asset {
                    Some(asset) => format!("{} · {}", format_bytes(asset.size), asset.name),
                    None => "Actualización manual".to_string(),
                };
                (
                    available.version.clone(),
                    date,
                    available.notes.clone(),
                    size,
                )
            }
            None => (String::new(), String::new(), String::new(), String::new()),
        };
        ui.set_update_version(version.into());
        ui.set_update_date(date.into());
        ui.set_update_notes(notes.into());
        ui.set_update_size(size.into());
    }

    let sync_all: Rc<dyn Fn()> = Rc::new({
        let window = window.clone_strong();
        let tray = tray.clone();
        let core = core.clone();
        let log_model = log_model.clone();
        let last_log_len = last_log_len.clone();
        let log_copied_at = log_copied_at.clone();
        move || {
            let core = core.borrow();
            sync(&window, &tray, &core);

            let lines = core.sanitize_logs(&logging::snapshot());
            if lines.len() != *last_log_len.borrow() {
                *last_log_len.borrow_mut() = lines.len();
                log_model.set_vec(
                    lines
                        .into_iter()
                        .map(SharedString::from)
                        .collect::<Vec<_>>(),
                );
            }

            let copied = log_copied_at
                .borrow()
                .is_some_and(|at| at.elapsed() < Duration::from_millis(1600));
            window
                .global::<UiState>()
                .set_logs_copied(if copied { "Copiado" } else { "Copiar" }.into());
        }
    });

    // --- Callbacks de la ventana ---

    {
        let window_weak = window.as_weak();
        let core = core.clone();
        let sync_all = sync_all.clone();
        window.on_connect(move || {
            if let Some(window) = window_weak.upgrade() {
                pull_config(&window, &mut core.borrow_mut());
                core.borrow_mut().start();
                sync_all();
            }
        });
    }
    {
        let core = core.clone();
        let sync_all = sync_all.clone();
        window.on_disconnect(move || {
            core.borrow_mut().stop();
            sync_all();
        });
    }
    {
        let window_weak = window.as_weak();
        let core = core.clone();
        let sync_all = sync_all.clone();
        window.on_probe(move || {
            if let Some(window) = window_weak.upgrade() {
                pull_config(&window, &mut core.borrow_mut());
                core.borrow_mut().probe();
                sync_all();
            }
        });
    }
    window.on_open_repository(move || {
        if let Err(error) = open_url(REPO_URL) {
            tracing::warn!(%error, "no se pudo abrir el repositorio");
        }
    });
    window.on_open_faq(move || {
        if let Err(error) = open_url(FAQ_URL) {
            tracing::warn!(%error, "no se pudo abrir las preguntas frecuentes");
        }
    });
    window.on_open_hector(move || {
        if let Err(error) = open_url(HECTOR_URL) {
            tracing::warn!(%error, "no se pudo abrir el perfil de Héctor");
        }
    });
    window.on_open_marcel(move || {
        if let Err(error) = open_url(MARCEL_URL) {
            tracing::warn!(%error, "no se pudo abrir el perfil de Marcel");
        }
    });
    window.on_open_hector_linkedin(move || {
        if HECTOR_LINKEDIN_URL.is_empty() {
            return;
        }
        if let Err(error) = open_url(HECTOR_LINKEDIN_URL) {
            tracing::warn!(%error, "no se pudo abrir el LinkedIn de Héctor");
        }
    });
    window.on_open_marcel_linkedin(move || {
        if MARCEL_LINKEDIN_URL.is_empty() {
            return;
        }
        if let Err(error) = open_url(MARCEL_LINKEDIN_URL) {
            tracing::warn!(%error, "no se pudo abrir el LinkedIn de Marcel");
        }
    });
    {
        let core = core.clone();
        let sync_all = sync_all.clone();
        window.on_check_updates(move || {
            core.borrow_mut().check_updates_manual();
            sync_all();
        });
    }
    {
        let core = core.clone();
        let sync_all = sync_all.clone();
        window.on_update_primary(move || {
            let url = core.borrow_mut().update_primary();
            if let Some(url) = url
                && let Err(error) = open_url(&url)
            {
                tracing::warn!(%error, "no se pudo abrir la página de la versión");
            }
            sync_all();
        });
    }
    {
        let core = core.clone();
        window.on_update_open_release(move || {
            let url = core.borrow().update_release_url();
            if let Some(url) = url
                && let Err(error) = open_url(&url)
            {
                tracing::warn!(%error, "no se pudo abrir la página de la versión");
            }
        });
    }
    {
        let core = core.clone();
        let sync_all = sync_all.clone();
        window.on_dismiss_install_notice(move || {
            core.borrow_mut().update.dismiss_install_notice();
            sync_all();
        });
    }
    {
        let core = core.clone();
        let sync_all = sync_all.clone();
        window.on_update_dismiss(move || {
            core.borrow_mut().update_dismiss();
            sync_all();
        });
    }
    {
        let core = core.clone();
        let sync_all = sync_all.clone();
        window.on_update_cancel(move || {
            core.borrow_mut().update_cancel();
            sync_all();
        });
    }
    {
        let window_weak = window.as_weak();
        let core = core.clone();
        let sync_all = sync_all.clone();
        window.on_portal_login(move || {
            if let Some(window) = window_weak.upgrade() {
                pull_config(&window, &mut core.borrow_mut());
                core.borrow_mut().portal_login();
                sync_all();
            }
        });
    }
    {
        let core = core.clone();
        let sync_all = sync_all.clone();
        window.on_open_intranet(move || {
            if let Err(error) = open_url(INTRANET_URL) {
                tracing::warn!(%error, "no se pudo abrir la intranet");
                core.borrow_mut().fail(guidance::browser_failed());
            }
            sync_all();
        });
    }
    {
        let core = core.clone();
        window.on_theme_toggled(move |light| {
            let mut core = core.borrow_mut();
            core.light_mode = light;
            core.save_prefs();
        });
    }
    {
        let window_weak = window.as_weak();
        window.on_password_edited(move |value| {
            if let Some(window) = window_weak.upgrade() {
                window
                    .global::<UiState>()
                    .set_password_mask(mask_password(&value).into());
            }
        });
    }
    {
        let window_weak = window.as_weak();
        let core = core.clone();
        let sync_all = sync_all.clone();
        window.on_save_credentials(move || {
            if let Some(window) = window_weak.upgrade() {
                pull_config(&window, &mut core.borrow_mut());
                core.borrow_mut().save_credentials();
                sync_all();
            }
        });
    }
    {
        let window_weak = window.as_weak();
        let core = core.clone();
        let sync_all = sync_all.clone();
        window.on_save_prefs(move || {
            if let Some(window) = window_weak.upgrade() {
                pull_prefs(&window, &mut core.borrow_mut());
                core.borrow().save_prefs();
                sync_all();
            }
        });
    }
    {
        let core = core.clone();
        let sync_all = sync_all.clone();
        window.on_set_autostart(move |enabled| {
            core.borrow_mut().apply_autostart(enabled);
            sync_all();
        });
    }
    {
        let log_copied_at = log_copied_at.clone();
        let sync_all = sync_all.clone();
        window.on_copy_logs({
            let core = core.clone();
            move || {
                let lines = logging::snapshot();
                let text = core.borrow().sanitize_text(&lines.join("\n"));
                match copy_text(&text) {
                    Ok(()) => {
                        tracing::info!(lineas = lines.len(), "registro copiado al portapapeles");
                        *log_copied_at.borrow_mut() = Some(Instant::now());
                        sync_all();
                    }
                    Err(error) => tracing::warn!(%error, "no se pudo copiar el registro"),
                }
            }
        });
    }
    {
        let window_weak = window.as_weak();
        let core = core.clone();
        let sync_all = sync_all.clone();
        window.on_export_diagnostic(move || {
            if let Some(window) = window_weak.upgrade() {
                let report = {
                    let core = core.borrow();
                    core.diagnostic_report(&logging::snapshot())
                };
                let status = match upr_proxy_app::diagnostics::export_to_default(&report) {
                    Ok(path) => {
                        tracing::info!(ruta = %path.display(), "diagnóstico exportado");
                        format!("Diagnóstico guardado en {}", path.display())
                    }
                    Err(error) => {
                        tracing::warn!(%error, "no se pudo exportar el diagnóstico");
                        format!("No se pudo guardar el diagnóstico: {error}")
                    }
                };
                window
                    .global::<UiState>()
                    .set_logs_export_status(status.into());
                sync_all();
            }
        });
    }
    // --- Callbacks de la bandeja ---
    {
        let weak = window.as_weak();
        tray.on_open(move || {
            if let Some(window) = weak.upgrade() {
                let _ = window.show();
            }
        });
    }
    {
        let weak = window.as_weak();
        let core = core.clone();
        let sync_all = sync_all.clone();
        tray.on_toggle(move || {
            if let Some(window) = weak.upgrade() {
                pull_config(&window, &mut core.borrow_mut());
                core.borrow_mut().toggle();
                sync_all();
            }
        });
    }
    {
        let weak = window.as_weak();
        let core = core.clone();
        let sync_all = sync_all.clone();
        tray.on_portal(move || {
            if let Some(window) = weak.upgrade() {
                pull_config(&window, &mut core.borrow_mut());
                core.borrow_mut().portal_login();
                sync_all();
            }
        });
    }
    {
        let core = core.clone();
        let tray_quit = tray.clone();
        tray.on_quit(move || {
            core.borrow_mut().shutdown();
            tray_quit.hide().ok();
            let _ = slint::quit_event_loop();
        });
    }

    // Cierre de ventana: a la bandeja si está configurado; si no, sale.
    {
        let weak = window.as_weak();
        let core = core.clone();
        let tray = tray.clone();
        window.window().on_close_requested({
            let window_weak = weak.clone();
            move || {
                let close_to_tray = core.borrow().close_to_tray;
                if close_to_tray {
                    CloseRequestResponse::HideWindow
                } else {
                    if let Some(window) = window_weak.upgrade() {
                        window.hide().ok();
                    }
                    core.borrow_mut().shutdown();
                    tray.hide().ok();
                    let _ = slint::quit_event_loop();
                    CloseRequestResponse::KeepWindowShown
                }
            }
        });
    }

    // --- Sondeo periódico del núcleo ---
    let poll = slint::Timer::default();
    {
        let core = core.clone();
        let tray = tray.clone();
        let weak = window.as_weak();
        let sync_all = sync_all.clone();
        poll.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(120),
            move || {
                if weak.upgrade().is_none() {
                    return;
                }
                let quit = core.borrow_mut().poll();
                if quit && !core.borrow().quitting {
                    core.borrow_mut().quitting = true;
                    core.borrow_mut().shutdown();
                    tray.hide().ok();
                    let _ = slint::quit_event_loop();
                    return;
                }
                sync_all();
            },
        );
    }

    sync_all();
    core.borrow_mut().check_updates_auto();

    // Repetición periódica del chequeo automático mientras la app sigue abierta.
    let update_timer = slint::Timer::default();
    {
        let core = core.clone();
        update_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_secs(6 * 60 * 60),
            move || {
                core.borrow_mut().check_updates_auto();
            },
        );
    }

    #[cfg(debug_assertions)]
    if let Some(size) = debug_window_size() {
        window.window().set_size(size);
    }

    if !args.hidden {
        window.show()?;
    }
    tray.show()?;

    #[cfg(debug_assertions)]
    let _screenshot_timer = schedule_screenshot(&window);
    #[cfg(debug_assertions)]
    let _autoclose_timer = schedule_autoclose(&window, &core, &tray);
    slint::run_event_loop()?;
    core.borrow_mut().shutdown();
    Ok(())
}

/// Si la app se cierra de golpe, el proxy del sistema no puede quedarse puesto:
/// dejaría al equipo sin red. El enganche de pánico lo restaura.
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        upr_proxy_app::restore_system_proxy();
        upr_proxy_app::cleanup_transparent_tls();
        previous(info);
    }));
}

#[cfg(debug_assertions)]
fn debug_window_size() -> Option<slint::LogicalSize> {
    let raw = std::env::var("UPR_PROXY_SIZE").ok()?;
    let (width, height) = raw.split_once('x')?;
    Some(slint::LogicalSize::new(
        width.trim().parse().ok()?,
        height.trim().parse().ok()?,
    ))
}

/// Cierra la app tras `UPR_PROXY_AUTOCLOSE_MS`: humo de CI sin interacción.
#[cfg(debug_assertions)]
fn schedule_autoclose(
    window: &AppWindow,
    core: &Rc<RefCell<AppCore>>,
    tray: &AppTray,
) -> Option<slint::Timer> {
    let milliseconds = std::env::var("UPR_PROXY_AUTOCLOSE_MS")
        .ok()?
        .parse::<u64>()
        .ok()?;
    let weak = window.as_weak();
    let core = core.clone();
    let tray = tray.clone_strong();
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::SingleShot,
        Duration::from_millis(milliseconds),
        move || {
            if let Some(window) = weak.upgrade() {
                window.hide().ok();
            }
            core.borrow_mut().shutdown();
            tray.hide().ok();
            let _ = slint::quit_event_loop();
        },
    );
    Some(timer)
}

/// Captura la ventana a un PPM cuando `UPR_PROXY_SCREENSHOT` está definido.
#[cfg(debug_assertions)]
fn schedule_screenshot(window: &AppWindow) -> Option<slint::Timer> {
    let path = std::env::var_os("UPR_PROXY_SCREENSHOT").map(std::path::PathBuf::from)?;
    let delay = std::env::var("UPR_PROXY_SCREENSHOT_DELAY_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(700);
    let weak = window.as_weak();
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::SingleShot,
        Duration::from_millis(delay),
        move || {
            if let Some(window) = weak.upgrade() {
                match window.window().take_snapshot() {
                    Ok(image) => {
                        if let Err(error) = write_ppm(&image, &path) {
                            eprintln!("no se pudo guardar la captura: {error}");
                        }
                    }
                    Err(error) => eprintln!("no se pudo capturar la ventana: {error}"),
                }
            }
            std::process::exit(0);
        },
    );
    Some(timer)
}

#[cfg(debug_assertions)]
fn write_ppm(
    image: &slint::SharedPixelBuffer<slint::Rgba8Pixel>,
    path: &std::path::Path,
) -> std::io::Result<()> {
    use std::io::Write as _;

    let mut file = std::fs::File::create(path)?;
    write!(file, "P6\n{} {}\n255\n", image.width(), image.height())?;
    for pixel in image.as_slice() {
        file.write_all(&[pixel.r, pixel.g, pixel.b])?;
    }
    Ok(())
}

/// Ordena las herramientas de portapapeles según la sesión gráfica.
///
/// Wayland necesita `wl-copy` para publicar en el compositor; X11 usa
/// `xclip` o `xsel`. Se prueban todas en orden por si alguna no está
/// instalada o falla.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn linux_clipboard_candidates(wayland: bool) -> &'static [(&'static str, &'static [&'static str])] {
    const WAYLAND: &[(&str, &[&str])] = &[
        ("wl-copy", &[]),
        ("xclip", &["-selection", "clipboard"]),
        ("xsel", &["--clipboard", "--input"]),
    ];
    const X11: &[(&str, &[&str])] = &[
        ("xclip", &["-selection", "clipboard"]),
        ("xsel", &["--clipboard", "--input"]),
        ("wl-copy", &[]),
    ];

    if wayland { WAYLAND } else { X11 }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn copy_text(text: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::Stdio;

    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let mut errors = Vec::new();

    for (program, args) in linux_clipboard_candidates(wayland) {
        let child = Command::new(program)
            .args(*args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();

        let mut child = match child {
            Ok(child) => child,
            Err(error) => {
                errors.push(format!("{program}: {error}"));
                continue;
            }
        };

        let written = child
            .stdin
            .take()
            .ok_or_else(|| format!("{program}: sin entrada estándar"))
            .and_then(|mut stdin| {
                stdin
                    .write_all(text.as_bytes())
                    .map_err(|error| format!("{program}: {error}"))
            });
        if let Err(error) = written {
            let _ = child.wait();
            errors.push(error);
            continue;
        }

        match child.wait() {
            Ok(status) if status.success() => return Ok(()),
            Ok(status) => errors.push(format!("{program} terminó con {status}")),
            Err(error) => errors.push(format!("{program}: {error}")),
        }
    }

    if errors.is_empty() {
        Err("No se pudo copiar al portapapeles.".to_string())
    } else {
        Err(format!(
            "No se pudo copiar al portapapeles: {}",
            errors.join("; ")
        ))
    }
}

#[cfg(target_os = "macos")]
fn copy_text(text: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::Stdio;

    let mut child = Command::new("pbcopy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("No se pudo copiar al portapapeles: {error}"))?;
    child
        .stdin
        .take()
        .ok_or_else(|| "No se pudo copiar al portapapeles.".to_string())?
        .write_all(text.as_bytes())
        .map_err(|error| format!("No se pudo copiar al portapapeles: {error}"))?;
    let status = child
        .wait()
        .map_err(|error| format!("No se pudo copiar al portapapeles: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "No se pudo copiar al portapapeles: pbcopy {status}"
        ))
    }
}

#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn copy_text(text: &str) -> Result<(), String> {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
    };
    use windows_sys::Win32::System::Ole::CF_UNICODETEXT;

    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);

    // El portapapeles puede estar ocupado un instante por otra aplicación.
    let mut opened = 0;
    for _ in 0..5 {
        // SAFETY: `OpenClipboard` solo recibe un propietario nulo, que es el
        // uso documentado para abrir el portapapeles sin ventana asociada.
        opened = unsafe { OpenClipboard(std::ptr::null_mut()) };
        if opened != 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if opened == 0 {
        return Err("No se pudo abrir el portapapeles.".to_string());
    }

    // SAFETY: el bloque mantiene el portapapeles abierto y libera el bloque
    // global si `SetClipboardData` falla; tras tener éxito, el sistema pasa a
    // ser dueño de la memoria y no debe liberarse aquí.
    unsafe {
        let result = if EmptyClipboard() == 0 {
            Err("No se pudo vaciar el portapapeles.".to_string())
        } else {
            let bytes = wide.len() * std::mem::size_of::<u16>();
            let handle = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if handle.is_null() {
                Err("No hay memoria para copiar al portapapeles.".to_string())
            } else {
                let pointer = GlobalLock(handle) as *mut u16;
                if pointer.is_null() {
                    GlobalFree(handle);
                    Err("No se pudo bloquear la memoria del portapapeles.".to_string())
                } else {
                    std::ptr::copy_nonoverlapping(wide.as_ptr(), pointer, wide.len());
                    let _ = GlobalUnlock(handle);
                    if SetClipboardData(u32::from(CF_UNICODETEXT), handle).is_null() {
                        GlobalFree(handle);
                        Err("No se pudo escribir en el portapapeles.".to_string())
                    } else {
                        Ok(())
                    }
                }
            }
        };
        let _ = CloseClipboard();
        result
    }
}

#[cfg(target_os = "macos")]
fn open_url(url: &str) -> Result<(), String> {
    Command::new("open")
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("No se pudo abrir el navegador: {error}"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn open_url(url: &str) -> Result<(), String> {
    Command::new("xdg-open")
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("No se pudo abrir el navegador: {error}"))
}

#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn open_url(url: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let operation: Vec<u16> = "open\0".encode_utf16().collect();
    let file: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();

    // SAFETY: ambos punteros apuntan a cadenas UTF-16 terminadas en nulo y
    // siguen vivos durante la llamada.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize > 32 {
        Ok(())
    } else {
        Err(format!(
            "No se pudo abrir el navegador (código {}).",
            result as isize
        ))
    }
}

/// Sustituye cada carácter de la contraseña por un asterisco para mostrarla.
fn mask_password(password: &str) -> String {
    "*".repeat(password.chars().count())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_clipboard_prefers_the_session_tool() {
        let wayland = linux_clipboard_candidates(true);
        assert_eq!(
            wayland.first().map(|(program, _)| *program),
            Some("wl-copy")
        );
        assert!(wayland.iter().any(|(program, _)| *program == "xclip"));
        assert!(wayland.iter().any(|(program, _)| *program == "xsel"));

        let x11 = linux_clipboard_candidates(false);
        assert_eq!(x11.first().map(|(program, _)| *program), Some("xclip"));
        assert!(x11.iter().any(|(program, _)| *program == "xsel"));
        assert_eq!(x11.last().map(|(program, _)| *program), Some("wl-copy"));
    }
}

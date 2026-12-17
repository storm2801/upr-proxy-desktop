//! Spike de interfaz Slint para UPR Proxy Desktop.
//!
//! No habla con el proxy real: solo valida bandeja, iconos SVG, animaciones,
//! listas y el coste de arranque antes de decidir la migración.

slint::include_modules!();

use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{ModelRc, Timer, TimerMode, VecModel};

fn main() -> Result<(), slint::PlatformError> {
    let started = Instant::now();

    let window = SpikeWindow::new()?;
    let tray = Rc::new(SpikeTray::new()?);

    let state = window.global::<AppState>();
    let logs = Rc::new(VecModel::<slint::SharedString>::from(vec![
        "spike iniciado".into(),
    ]));
    state.set_log_lines(ModelRc::from(logs.clone()));
    state.set_requests(0);

    let weak = window.as_weak();
    window.on_toggle({
        let logs = logs.clone();
        let tray = tray.clone();
        move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let state = window.global::<AppState>();
            let running = !state.get_running();
            state.set_running(running);
            tray.set_running(running);
            logs.push(slint::SharedString::from(if running {
                "conectar: proxy local iniciado (simulado)"
            } else {
                "desconectar: proxy local detenido (simulado)"
            }));
        }
    });

    let weak = window.as_weak();
    window.on_clear_logs(move || {
        if let Some(window) = weak.upgrade() {
            window.global::<AppState>().set_log_lines(ModelRc::from(Rc::new(
                VecModel::<slint::SharedString>::from(vec!["registro limpio".into()]),
            )));
        }
    });

    window.on_open_intranet(|| {
        eprintln!("spike: abrir intranet (no implementado en el spike)");
    });

    let weak = window.as_weak();
    tray.on_open(move || {
        if let Some(window) = weak.upgrade() {
            let _ = window.show();
        }
    });

    let weak = window.as_weak();
    tray.on_toggle({
        let logs = logs.clone();
        let tray = tray.clone();
        move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let state = window.global::<AppState>();
            let running = !state.get_running();
            state.set_running(running);
            tray.set_running(running);
            logs.push(slint::SharedString::from(if running {
                "conectar desde bandeja (simulado)"
            } else {
                "desconectar desde bandeja (simulado)"
            }));
        }
    });

    tray.on_quit(|| {
        eprintln!("spike: salir");
        let _ = slint::quit_event_loop();
    });

    // Solicitudes simuladas mientras hay conexión: 1 por segundo.
    let tick = Timer::default();
    {
        let logs = logs.clone();
        let weak = window.as_weak();
        tick.start(TimerMode::Repeated, Duration::from_secs(1), move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let state = window.global::<AppState>();
            if state.get_running() {
                let requests = state.get_requests() + 1;
                state.set_requests(requests);
                logs.push(slint::SharedString::from(format!(
                    "solicitud {requests} completada"
                )));
            }
        });
    }

    window.show()?;
    tray.show()?;
    eprintln!("spike: arranque {:?}", started.elapsed());

    // Cierre automático para pruebas de humo en CI (`SPIKE_AUTOCLOSE_MS`).
    let autoclose = Timer::default();
    if let Some(ms) = std::env::var("SPIKE_AUTOCLOSE_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
    {
        autoclose.start(
            TimerMode::SingleShot,
            Duration::from_millis(ms),
            || {
                let _ = slint::quit_event_loop();
            },
        );
    }

    slint::run_event_loop()?;
    eprintln!("spike: cierre tras {:?}", started.elapsed());
    Ok(())
}

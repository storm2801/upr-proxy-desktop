//! Icono de bandeja y su menú.
//!
//! `tray_icon` exige crear el icono en el hilo principal con el bucle de
//! eventos ya en marcha, así que la app lo construye en el primer fotograma.

use tray_icon::TrayIcon;
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};

use eframe::egui;

use crate::icon;

/// Acción pedida desde el menú de la bandeja.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Open,
    Toggle,
    Portal,
    Quit,
}

pub struct Tray {
    _icon: TrayIcon,
    open: MenuId,
    toggle: MenuItem,
    portal: MenuId,
    quit: MenuId,
}

impl Tray {
    /// Construye el icono y el menú. Devuelve `None` si el sistema no lo
    /// soporta; la app sigue funcionando sin bandeja.
    pub fn new() -> Option<Self> {
        let menu = Menu::new();
        let open = MenuItem::with_id("abrir", "Abrir UPR Proxy", true, None);
        let toggle = MenuItem::with_id("alternar", "Conectar", true, None);
        let portal = MenuItem::with_id("portal", "Iniciar sesión en el portal", true, None);
        let quit = MenuItem::with_id("salir", "Salir", true, None);
        let separator = PredefinedMenuItem::separator();

        menu.append_items(&[&open, &separator, &toggle, &portal, &separator, &quit])
            .ok()?;

        let mut builder = tray_icon::TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("UPR Proxy")
            .with_menu_on_left_click(true);

        if let Some(tray_icon) = icon::tray_icon() {
            #[cfg(target_os = "macos")]
            {
                builder = builder.with_icon_templated(tray_icon);
            }
            #[cfg(not(target_os = "macos"))]
            {
                builder = builder.with_icon(tray_icon);
            }
        }

        let tray = builder.build().ok()?;

        Some(Self {
            _icon: tray,
            open: open.id().clone(),
            toggle,
            portal: portal.id().clone(),
            quit: quit.id().clone(),
        })
    }

    /// Refleja el estado del proxy en la etiqueta del menú.
    pub fn set_running(&self, running: bool) {
        self.toggle
            .set_text(if running { "Desconectar" } else { "Conectar" });
    }

    /// Escucha el menú en un hilo aparte y pide un repintado al llegar algo.
    ///
    /// Así la interfaz no tiene que despertarse cada cuarto de segundo solo
    /// para mirar si hubo un clic en la bandeja.
    pub fn listen(&self, ctx: egui::Context) {
        std::thread::spawn(move || {
            let events = MenuEvent::receiver();
            while events.recv().is_ok() {
                ctx.request_repaint();
            }
        });
    }

    /// Recoge los eventos acumulados desde el último fotograma.
    pub fn poll(&mut self) -> Vec<TrayAction> {
        let mut actions = Vec::new();

        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.open {
                actions.push(TrayAction::Open);
            } else if event.id == self.toggle.id().clone() {
                actions.push(TrayAction::Toggle);
            } else if event.id == self.portal {
                actions.push(TrayAction::Portal);
            } else if event.id == self.quit {
                actions.push(TrayAction::Quit);
            }
        }

        actions
    }
}

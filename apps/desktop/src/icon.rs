//! Recursos gráficos compartidos: logo, icono de ventana e icono de bandeja.

use eframe::egui;
use image::{RgbaImage, imageops::FilterType};

/// Logo de la app Android, incluido en el binario.
const LOGO_PNG: &[u8] = include_bytes!("../assets/logo.png");

/// Icono de la aplicación (verde redondeado con logo blanco) para ventana.
const APP_ICON_PNG: &[u8] = include_bytes!("../assets/app-icon-256.png");

fn decode() -> RgbaImage {
    image::load_from_memory(LOGO_PNG)
        .expect("el logo incluido no es un PNG válido")
        .to_rgba8()
}

/// Logo completo en RGBA, listo para `egui::ColorImage`.
pub fn logo_rgba() -> (Vec<u8>, u32, u32) {
    let image = decode();
    (image.as_raw().clone(), image.width(), image.height())
}

/// Icono de la ventana y del Dock.
pub fn window_icon() -> egui::IconData {
    let image = image::load_from_memory(APP_ICON_PNG)
        .expect("el icono incluido no es un PNG válido")
        .to_rgba8();
    let (width, height) = (image.width(), image.height());
    egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    }
}

/// Icono de bandeja. En macOS se usa como plantilla: silueta negra con alfa,
/// que el sistema colorea según el tema claro u oscuro.
pub fn tray_icon() -> Option<tray_icon::Icon> {
    let image = decode();
    let size = 32;
    let resized = image::imageops::resize(&image, size, size, FilterType::Lanczos3);
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);

    for pixel in resized.pixels() {
        let [r, g, b, a] = pixel.0;
        // Luminancia aproximada; el logo es verde sobre blanco.
        let luma = (u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114) / 1000;
        let alpha = if a == 0 {
            0
        } else {
            (255u32.saturating_sub(luma) * u32::from(a) / 255) as u8
        };
        rgba.extend_from_slice(&[0, 0, 0, alpha]);
    }

    tray_icon::Icon::from_rgba(rgba, size, size).ok()
}

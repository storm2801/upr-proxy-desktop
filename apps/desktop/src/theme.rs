//! Paleta, tipografía, estilos y medidas compartidas de la interfaz.
//!
//! La identidad sigue siendo la de la app móvil (verde UPR), pero afinada para
//! escritorio: superficies limpias, jerarquía tipográfica clara y una sola
//! escala de espaciado.

use eframe::egui::{self, FontFamily};

// --- Paleta ---------------------------------------------------------------

pub const HERO_LEFT: egui::Color32 = egui::Color32::from_rgb(0x0B, 0x33, 0x20);
pub const HERO_RIGHT: egui::Color32 = egui::Color32::from_rgb(0x1E, 0x7A, 0x4B);
pub const HERO_BOTTOM_LEFT: egui::Color32 = egui::Color32::from_rgb(0x0E, 0x44, 0x2A);
pub const HERO_BOTTOM_RIGHT: egui::Color32 = egui::Color32::from_rgb(0x17, 0x62, 0x3C);
pub const GREEN_DARK: egui::Color32 = egui::Color32::from_rgb(0x0E, 0x3D, 0x26);
pub const GREEN: egui::Color32 = egui::Color32::from_rgb(0x15, 0x7A, 0x49);
pub const GREEN_BRIGHT: egui::Color32 = egui::Color32::from_rgb(0x1F, 0xA4, 0x5F);
pub const GREEN_SOFT: egui::Color32 = egui::Color32::from_rgb(0xEA, 0xF5, 0xEF);
pub const GREEN_MINT: egui::Color32 = egui::Color32::from_rgb(0xC4, 0xE6, 0xD2);
pub const BG: egui::Color32 = egui::Color32::from_rgb(0xF4, 0xF7, 0xF5);
pub const SURFACE: egui::Color32 = egui::Color32::WHITE;
pub const SURFACE_SOFT: egui::Color32 = egui::Color32::from_rgb(0xF7, 0xFA, 0xF8);
pub const SURFACE_HOVER: egui::Color32 = egui::Color32::from_rgb(0xEF, 0xF6, 0xF2);
pub const BORDER: egui::Color32 = egui::Color32::from_rgb(0xE3, 0xEB, 0xE6);
pub const BORDER_STRONG: egui::Color32 = egui::Color32::from_rgb(0xD5, 0xE1, 0xDA);
pub const BORDER_HOVER: egui::Color32 = egui::Color32::from_rgb(0xBF, 0xD8, 0xC9);
pub const TEXT: egui::Color32 = egui::Color32::from_rgb(0x14, 0x20, 0x1A);
pub const GRAY: egui::Color32 = egui::Color32::from_rgb(0x5B, 0x6C, 0x62);
pub const GRAY_LIGHT: egui::Color32 = egui::Color32::from_rgb(0x8A, 0x9A, 0x91);
pub const RED: egui::Color32 = egui::Color32::from_rgb(0xC4, 0x3D, 0x2F);
pub const RED_SOFT: egui::Color32 = egui::Color32::from_rgb(0xFB, 0xEC, 0xEA);
pub const RED_BORDER: egui::Color32 = egui::Color32::from_rgb(0xF0, 0xD2, 0xCD);
pub const AMBER: egui::Color32 = egui::Color32::from_rgb(0xC8, 0x87, 0x1F);
pub const AMBER_BORDER: egui::Color32 = egui::Color32::from_rgb(0xF0, 0xE2, 0xC4);
pub const GREEN_BORDER: egui::Color32 = egui::Color32::from_rgb(0xC9, 0xE4, 0xD4);
pub const AMBER_DARK: egui::Color32 = egui::Color32::from_rgb(0x8A, 0x5D, 0x14);
pub const AMBER_SOFT: egui::Color32 = egui::Color32::from_rgb(0xFD, 0xF6, 0xE7);
pub const TRACK_OFF: egui::Color32 = egui::Color32::from_rgb(0xD7, 0xE2, 0xDB);
pub const WHITE: egui::Color32 = egui::Color32::WHITE;

// --- Medidas --------------------------------------------------------------

/// Ancho máximo del contenido. En ventanas maximizadas las tarjetas se quedan
/// centradas en vez de estirarse de borde a borde.
pub const MAX_CONTENT: f32 = 1180.0;
/// Cuánto suben las tarjetas sobre la cabecera verde.
pub const HERO_OVERLAP: f32 = 34.0;
/// A partir de este ancho de ventana las dos columnas caben con holgura.
pub const TWO_COLUMNS_MIN: f32 = 900.0;

pub const PLATFORM: &str = if cfg!(target_os = "macos") {
    "macOS"
} else if cfg!(target_os = "windows") {
    "Windows"
} else {
    "Linux"
};

/// Puntos de ruptura según el ancho real de la ventana.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Breakpoint {
    /// Una columna, márgenes ajustados.
    Compact,
    /// Dos columnas y márgenes amplios.
    Wide,
}

impl Breakpoint {
    pub fn of(width: f32) -> Self {
        if width < TWO_COLUMNS_MIN {
            Self::Compact
        } else {
            Self::Wide
        }
    }

    pub fn page_pad(self) -> f32 {
        match self {
            Self::Compact => 16.0,
            Self::Wide => 24.0,
        }
    }

    pub fn gap(self) -> f32 {
        match self {
            Self::Compact => 12.0,
            Self::Wide => 20.0,
        }
    }

    pub fn compact(self) -> bool {
        matches!(self, Self::Compact)
    }
}

// --- Tipografía y estilo --------------------------------------------------

pub fn install(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Light);
    install_fonts(ctx);

    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(14.0, 9.0);
        style.spacing.interact_size.y = 32.0;
        style.spacing.scroll = egui::style::ScrollStyle::floating();

        style.visuals.panel_fill = BG;
        style.visuals.window_fill = SURFACE;
        style.visuals.override_text_color = Some(TEXT);
        style.visuals.extreme_bg_color = SURFACE_SOFT;
        style.visuals.faint_bg_color = SURFACE_SOFT;
        style.visuals.selection.bg_fill = GREEN_MINT;
        style.visuals.selection.stroke = egui::Stroke::new(1.0, GREEN);
        style.visuals.hyperlink_color = GREEN;
        style.visuals.text_cursor.stroke = egui::Stroke::new(1.5, GREEN);

        style.visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, BORDER);
        style.visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(10);
        style.visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(10);
        style.visuals.widgets.active.corner_radius = egui::CornerRadius::same(10);
        style.visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, BORDER_STRONG);
        style.visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, BORDER_HOVER);
        style.visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, GREEN);

        style.text_styles.insert(
            egui::TextStyle::Body,
            egui::FontId::new(13.5, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Button,
            egui::FontId::new(13.5, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Small,
            egui::FontId::new(11.5, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Heading,
            egui::FontId::new(22.0, FontFamily::Proportional),
        );
    });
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

pub fn medium(size: f32) -> egui::FontId {
    egui::FontId::new(size, FontFamily::Name("medium".into()))
}

pub fn semibold(size: f32) -> egui::FontId {
    egui::FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn bold(size: f32) -> egui::FontId {
    egui::FontId::new(size, FontFamily::Name("bold".into()))
}

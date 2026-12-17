//! Piezas de interfaz reutilizables.
//!
//! Todo se dibuja con la paleta y la escala de [`crate::theme`] para que las
//! tarjetas, los campos y los botones se vean iguales en macOS, Linux y
//! Windows, sin depender de los estilos nativos de cada plataforma.

use eframe::egui::{
    self, Align2, CornerRadius, Margin, Response, RichText, Sense, Stroke, StrokeKind,
};

use crate::theme::{
    AMBER_DARK, AMBER_SOFT, BORDER, BORDER_HOVER, BORDER_STRONG, GRAY, GRAY_LIGHT, GREEN,
    GREEN_BRIGHT, GREEN_DARK, GREEN_MINT, GREEN_SOFT, SURFACE, SURFACE_HOVER, SURFACE_SOFT, TEXT,
    TRACK_OFF, WHITE, bold, medium, semibold,
};

/// Tarjeta blanca con borde y sombra suave.
pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::NONE
        .fill(SURFACE)
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::same(20))
        .stroke(Stroke::new(1.0, BORDER))
        .shadow(egui::epaint::Shadow {
            offset: [0, 5],
            blur: 20,
            spread: 0,
            color: egui::Color32::from_black_alpha(14),
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Título y descripción al inicio de una tarjeta.
pub fn card_header(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).font(bold(17.0)).color(GREEN_DARK));
    ui.add_space(2.0);
    ui.label(RichText::new(subtitle).font(medium(12.0)).color(GRAY));
}

/// Etiqueta pequeña en mayúsculas, para separar bloques dentro de una tarjeta.
pub fn section_label(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .font(semibold(10.0))
            .color(GRAY_LIGHT)
            .extra_letter_spacing(1.1),
    );
}

/// Etiqueta de un campo de formulario.
pub fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).font(medium(11.5)).color(GRAY));
    ui.add_space(3.0);
}

pub fn divider(ui: &mut egui::Ui) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0, BORDER);
}

/// Aviso ámbar para explicar por qué unos campos están bloqueados.
pub fn locked_note(ui: &mut egui::Ui, text: &str) {
    egui::Frame::NONE
        .fill(AMBER_SOFT)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text).font(medium(11.5)).color(AMBER_DARK));
        });
}

/// Píldora compacta con texto, para estados secundarios.
pub fn chip(ui: &mut egui::Ui, text: &str, fg: egui::Color32, bg: egui::Color32) {
    egui::Frame::NONE
        .fill(bg)
        .corner_radius(CornerRadius::same(100))
        .inner_margin(Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.label(RichText::new(text).font(semibold(10.5)).color(fg));
        });
}

/// Tarjeta de métrica. `detail` añade una segunda línea más discreta.
pub fn metric_tile(
    ui: &mut egui::Ui,
    width: f32,
    label: &str,
    value: &str,
    detail: Option<&str>,
    interactive: bool,
) -> Response {
    let width = width.max(40.0);
    let height = if detail.is_some() { 64.0 } else { 58.0 };
    let sense = if interactive {
        Sense::click()
    } else {
        Sense::hover()
    };

    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    let response = ui.interact(rect, ui.scope_id().with(("metrica", label)), sense);
    let hovered = interactive && response.hovered();

    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(12),
        if hovered { SURFACE_HOVER } else { SURFACE_SOFT },
    );
    if hovered {
        painter.rect_stroke(
            rect,
            CornerRadius::same(12),
            Stroke::new(1.0, BORDER_HOVER),
            StrokeKind::Inside,
        );
    }

    let text_width = (width - 24.0).max(20.0);
    let label_galley = painter.layout(label.to_uppercase(), semibold(9.0), GRAY_LIGHT, text_width);
    painter.galley(
        egui::pos2(rect.left() + 12.0, rect.top() + 9.0),
        label_galley,
        GRAY_LIGHT,
    );

    let value_galley = painter.layout(value.to_owned(), semibold(13.5), TEXT, text_width);
    painter.galley(
        egui::pos2(rect.left() + 12.0, rect.top() + 24.0),
        value_galley,
        TEXT,
    );

    if let Some(detail) = detail {
        let detail_galley = painter.layout(detail.to_owned(), medium(11.0), GRAY, text_width);
        painter.galley(
            egui::pos2(rect.left() + 12.0, rect.top() + 43.0),
            detail_galley,
            GRAY,
        );
    }

    if interactive {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Campo de texto con el estilo de la app. Devuelve la respuesta para poder
/// comprobar el foco o el envío.
pub fn text_input(
    ui: &mut egui::Ui,
    size: [f32; 2],
    value: &mut String,
    hint: &str,
    password: bool,
) -> Response {
    let enabled = ui.is_enabled();
    let background = if enabled { SURFACE_SOFT } else { SURFACE_HOVER };
    let text_color = if enabled { TEXT } else { GRAY_LIGHT };
    let frame = egui::Frame::NONE
        .fill(background)
        .corner_radius(CornerRadius::same(10))
        .stroke(Stroke::new(1.0, BORDER_STRONG))
        .inner_margin(Margin::symmetric(12, 11));

    let edit = egui::TextEdit::singleline(value)
        .hint_text(RichText::new(hint).font(medium(12.5)).color(GRAY_LIGHT))
        .frame(frame)
        .font(medium(13.5))
        .text_color(text_color)
        .password(password)
        .desired_width(f32::INFINITY);

    let response = ui.add_sized(size, edit);

    if enabled && response.has_focus() {
        ui.painter().rect_stroke(
            response.rect,
            CornerRadius::same(10),
            Stroke::new(1.5, GREEN),
            StrokeKind::Inside,
        );
    } else if enabled && response.hovered() {
        ui.painter().rect_stroke(
            response.rect,
            CornerRadius::same(10),
            Stroke::new(1.0, BORDER_HOVER),
            StrokeKind::Inside,
        );
    }

    response
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimaryTone {
    Connect,
    Disconnect,
}

/// Botón principal de la tarjeta de estado. Se dibuja a mano para tener
/// relleno sólido, sombra y realce al pasar el cursor iguales en las tres
/// plataformas.
pub fn primary_button(
    ui: &mut egui::Ui,
    label: &str,
    tone: PrimaryTone,
    enabled: bool,
) -> Response {
    let height = 50.0;
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::click());
    let response = if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };

    let hover = ui
        .ctx()
        .animate_bool(response.id.with("realce"), enabled && response.hovered());
    let pressed = enabled && response.is_pointer_button_down_on();
    let (base, bright) = match tone {
        PrimaryTone::Connect => (GREEN, GREEN_BRIGHT),
        PrimaryTone::Disconnect => (
            egui::Color32::from_rgb(0xA9, 0x31, 0x26),
            egui::Color32::from_rgb(0xD1, 0x4A, 0x3C),
        ),
    };
    let mut fill = mix_color(base, bright, hover * 0.85);
    if pressed {
        fill = mix_color(fill, egui::Color32::BLACK, 0.12);
    }
    if !enabled {
        fill = mix_color(fill, SURFACE_HOVER, 0.18);
    }

    let painter = ui.painter();
    let radius = CornerRadius::same(14);
    if enabled {
        painter.rect_filled(
            rect.translate(egui::vec2(0.0, 5.0)),
            radius,
            egui::Color32::from_black_alpha(20),
        );
        painter.rect_filled(
            rect.translate(egui::vec2(0.0, 2.0)),
            radius,
            egui::Color32::from_black_alpha(14),
        );
    }
    painter.rect_filled(rect, radius, fill);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        semibold(15.0),
        if enabled {
            WHITE
        } else {
            egui::Color32::from_white_alpha(235)
        },
    );

    if response.has_focus() {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(2.0, GREEN_BRIGHT),
            StrokeKind::Inside,
        );
    }

    response
}

/// Botón secundario, claro y con realce suave.
pub fn soft_button(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    label: &str,
    enabled: bool,
) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width.max(40.0), height), Sense::click());
    let response = if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };

    let hover = ui
        .ctx()
        .animate_bool(response.id.with("realce"), enabled && response.hovered());
    let pressed = enabled && response.is_pointer_button_down_on();
    let fill = if enabled {
        let fill = mix_color(GREEN_SOFT, GREEN_MINT, hover * 0.55);
        if pressed {
            mix_color(fill, GREEN_MINT, 0.6)
        } else {
            fill
        }
    } else {
        SURFACE_HOVER
    };
    let stroke = if enabled && hover > 0.05 {
        BORDER_HOVER
    } else {
        BORDER
    };

    let painter = ui.painter();
    let radius = CornerRadius::same(11);
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(rect, radius, Stroke::new(1.0, stroke), StrokeKind::Inside);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        semibold(12.5),
        if enabled { GREEN_DARK } else { GRAY_LIGHT },
    );

    if response.has_focus() {
        painter.rect_stroke(rect, radius, Stroke::new(1.5, GREEN), StrokeKind::Inside);
    }

    response
}

/// Fila de preferencia: título y explicación a la izquierda, interruptor a la
/// derecha. Toda la fila es clicable. Devuelve `true` si cambió.
pub fn toggle_row(ui: &mut egui::Ui, value: &mut bool, title: &str, hint: &str) -> bool {
    let width = ui.available_width();
    let switch_width = 42.0;
    let text_width = (width - 24.0 - switch_width - 14.0).max(80.0);

    let title_galley = ui
        .painter()
        .layout(title.to_owned(), medium(13.0), TEXT, text_width);
    let hint_galley = ui
        .painter()
        .layout(hint.to_owned(), medium(11.0), GRAY_LIGHT, text_width);
    let title_height = title_galley.size().y;
    let content_height = title_height + 3.0 + hint_galley.size().y;
    let height = (content_height + 24.0).max(56.0);

    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let animation = ui
        .ctx()
        .animate_bool(response.id.with("interruptor"), *value);

    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, CornerRadius::same(12), SURFACE_HOVER);
    }

    let text_top = rect.center().y - content_height / 2.0;
    painter.galley(egui::pos2(rect.left() + 12.0, text_top), title_galley, TEXT);
    painter.galley(
        egui::pos2(rect.left() + 12.0, text_top + title_height + 3.0),
        hint_galley,
        GRAY_LIGHT,
    );

    let track = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 12.0 - switch_width / 2.0, rect.center().y),
        egui::vec2(switch_width, 24.0),
    );
    painter.rect_filled(
        track,
        CornerRadius::same(12),
        mix_color(TRACK_OFF, GREEN, animation),
    );
    let knob_x = egui::lerp((track.left() + 12.0)..=(track.right() - 12.0), animation);
    painter.circle_filled(egui::pos2(knob_x, track.center().y), 9.0, WHITE);

    if response.clicked() {
        *value = !*value;
        ui.ctx().request_repaint();
        true
    } else {
        false
    }
}

/// Punto de estado con halo; `pulse` lo anima mientras se conecta.
pub fn status_dot(
    ui: &egui::Ui,
    center: egui::Pos2,
    radius: f32,
    color: egui::Color32,
    pulse: bool,
) {
    let painter = ui.painter();
    painter.circle_filled(
        center,
        radius + 3.0,
        egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 38),
    );

    if pulse {
        let time = ui.input(|input| input.time);
        let phase = ((time * 1.5) % 1.0) as f32;
        painter.circle_filled(
            center,
            radius + 3.0 + phase * 9.0,
            egui::Color32::from_rgba_unmultiplied(
                color.r(),
                color.g(),
                color.b(),
                ((1.0 - phase) * 80.0) as u8,
            ),
        );
    }

    painter.circle_filled(center, radius, color);
}

/// Degradado horizontal simple, usado por la cabecera.
pub fn paint_gradient(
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

pub fn mix_color(from: egui::Color32, to: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    let blend = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    egui::Color32::from_rgb(
        blend(from.r(), to.r()),
        blend(from.g(), to.g()),
        blend(from.b(), to.b()),
    )
}

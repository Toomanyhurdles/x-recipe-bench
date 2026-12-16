//! One file per panel. Each has a single `show(ui, state)` function.

pub mod camera;
pub mod crop;
pub mod editor;
pub mod info;
pub mod library;
pub mod log;
pub mod pad;
pub mod preview;
pub mod recipes;
pub mod slots;

use crate::border::Border;
use crate::photo::Crop;
use crate::orientation::Orientation;
use eframe::egui::{self, Rect, Ui, Vec2};

/// Draws `texture` as large as fits in `rect`, centred, keeping its shape,
/// turned as `orientation` says.
pub fn paint_fitted(ui: &Ui, rect: Rect, texture: &egui::TextureHandle, orientation: Orientation, crop: Option<Crop>) {
    paint_fitted_with_border(ui, rect, texture, orientation, crop, Border::default(), View::default(), None);
}

/// Where a picture was drawn.
#[derive(Debug, Clone, Copy)]
pub struct Painted {
    /// Screen points per pixel of the picture at zoom 1.
    pub fit: f32,
    /// The picture's size on screen at zoom 1 (without the border).
    pub shown: Vec2,
}

/// How far the picture is zoomed in and where it is looking.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// 1 shows the whole picture; 2 shows it twice as large.
    pub zoom: f32,
    /// How far the picture is shifted, as a fraction of the area it is
    /// drawn in (before zooming).
    pub pan: Vec2,
}

impl Default for View {
    fn default() -> Self {
        View { zoom: 1.0, pan: Vec2::ZERO }
    }
}

/// As [`paint_fitted`], with the border around the picture and zoomed and
/// shifted as `view` says, and `overlay` (a picture of the same size, such
/// as clipping marks) drawn over it the same way. Picture and border
/// together fill `rect` as far as they can at zoom 1.
#[allow(clippy::too_many_arguments)]
pub fn paint_fitted_with_border(
    ui: &Ui,
    rect: Rect,
    texture: &egui::TextureHandle,
    orientation: Orientation,
    crop: Option<Crop>,
    border: Border,
    view: View,
    overlay: Option<&egui::TextureHandle>,
) -> Option<Painted> {
    let whole = orientation.shown_size(texture.size_vec2());
    if whole.x <= 0.0 || whole.y <= 0.0 {
        return None;
    }
    // The part of the upright photo to show: all of it, or the crop.
    let aspect = whole.x / whole.y;
    let crop = crop.filter(|c| !c.is_none()).map(|c| c.fitted(aspect));
    let size = match crop {
        Some(c) => Vec2::new(c.w * whole.x, c.h * whole.y),
        None => whole,
    };
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let centre = rect.center() + view.pan * rect.size() * view.zoom;
    let edge = size.x.min(size.y) * border.fraction();
    let extra = size.x.min(size.y) * border.bottom_fraction();
    let outer = size + Vec2::new(2.0 * edge, 2.0 * edge + extra);
    let fit = (rect.width() / outer.x).min(rect.height() / outer.y);
    let scale = fit * view.zoom;
    // The picture sits above the middle when the bottom edge is wider.
    let fitted = Rect::from_center_size(centre - Vec2::new(0.0, extra * scale / 2.0), size * scale);
    if edge > 0.0 {
        let framed = Rect::from_center_size(centre, outer * scale);
        let [r, g, b] = border.color;
        painter.rect_filled(framed, 0.0, egui::Color32::from_rgb(r, g, b));
        // A hairline, so the border's edge shows on a light background.
        // It is not part of the exported picture.
        let hairline = ui.visuals().widgets.noninteractive.bg_stroke;
        painter.rect_stroke(framed, 0.0, hairline, egui::StrokeKind::Outside);
    }

    // A grid over the shown part, each point showing the point of the stored
    // picture that belongs there. Two triangles are enough unless the
    // perspective is corrected, which bends straight lines of the grid.
    let steps = if crop.is_some_and(|c| c.has_perspective()) { 16 } else { 1 };
    // Where a point of the upright photo is in the stored picture.
    let [top_left, top_right, _, bottom_left] = orientation.corners();
    let stored = |(u, v): (f32, f32)| top_left + (top_right - top_left) * u + (bottom_left - top_left) * v;
    let source = |u: f32, v: f32| match crop {
        Some(c) => c.source(c.x + u * c.w, c.y + v * c.h, aspect),
        None => (u, v),
    };
    for texture_id in std::iter::once(texture.id()).chain(overlay.map(|o| o.id())) {
        let mut mesh = egui::Mesh::with_texture(texture_id);
        for j in 0..=steps {
            for i in 0..=steps {
                let (u, v) = (i as f32 / steps as f32, j as f32 / steps as f32);
                let pos = fitted.min + fitted.size() * Vec2::new(u, v);
                mesh.vertices.push(egui::epaint::Vertex { pos, uv: stored(source(u, v)), color: egui::Color32::WHITE });
            }
        }
        let row = steps + 1;
        for j in 0..steps {
            for i in 0..steps {
                let a = (j * row + i) as u32;
                let (b, c, d) = (a + 1, a + row as u32 + 1, a + row as u32);
                mesh.indices.extend_from_slice(&[a, b, c, a, c, d]);
            }
        }
        painter.add(egui::Shape::mesh(mesh));
    }
    Some(Painted { fit, shown: size * fit })
}

/// A muted line of explanatory text.
pub fn hint(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).weak());
}

pub const GAP: Vec2 = Vec2::new(8.0, 8.0);

/// A right-click menu with Cut, Copy and Paste for a text field (egui's own
/// text fields only take the keyboard shortcuts). The commands go through
/// the window, like Ctrl+X / C / V, to the field, which is focused first.
pub trait TextMenu {
    fn with_text_menu(self) -> egui::Response;
}

impl TextMenu for egui::Response {
    fn with_text_menu(self) -> egui::Response {
        let field = self.clone();
        self.context_menu(|ui| {
            let mut command = None;
            if ui.button("Cut").clicked() {
                command = Some(egui::ViewportCommand::RequestCut);
            }
            if ui.button("Copy").clicked() {
                command = Some(egui::ViewportCommand::RequestCopy);
            }
            if ui.button("Paste").clicked() {
                command = Some(egui::ViewportCommand::RequestPaste);
            }
            if let Some(command) = command {
                field.request_focus();
                ui.ctx().send_viewport_cmd(command);
                ui.close();
            }
        });
        self
    }
}

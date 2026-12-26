//! Preview: the selected photo, developed by the camera when one is
//! connected. It can show 1, 2 or 4 copies of the photo, each with its own
//! recipe, for comparing looks. Clicking a copy makes it the one that the
//! recipe picker and the Editor change.

use super::{hint, paint_fitted_with_border, Painted, View};
use crate::state::{AppState, Slot};
use eframe::egui::{self, Color32, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let Some(raf) = state.selected.clone() else {
        ui.centered_and_justified(|ui| hint(ui, "Point at Photos on the left edge to choose a photo."));
        return;
    };
    // While a crop is being adjusted, the editor takes the panel's place.
    if state.crop_edit.as_ref().is_some_and(|edit| edit.raf != raf) {
        state.crop_edit = None;
    }
    if state.crop_edit.is_some() {
        super::crop::show(ui, state);
        return;
    }
    header(ui, state);
    ui.separator();

    let (area, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    ui.painter().rect_filled(area, 0.0, ui.visuals().extreme_bg_color);

    // The shape of the photo as shown, to choose the roomier arrangement.
    let orientation = state.orientation_of(&raf);
    let photo = match &state.embedded {
        Some((path, Slot::Ready(texture))) if path == &raf => orientation.shown_size(texture.size_vec2()),
        _ => Vec2::new(3.0, 2.0),
    };
    let cells = arrange(area, state.copies, photo);

    let mut clicked = None;
    let mut touch = Touch::default();
    for (index, cell) in cells.into_iter().enumerate() {
        let this = copy(ui, state, index, cell);
        if this.clicked {
            clicked = Some(index);
        }
        if this.zoom != 1.0 || this.pan != Vec2::ZERO || this.reset || this.pan_to.is_some() {
            touch = this;
        }
        if index == state.active_copy {
            state.fit_scale = this.fit.or(state.fit_scale);
        }
    }
    if let Some(index) = clicked {
        state.set_active_copy(index);
    }
    // Every copy shares one zoom and position, so they stay comparable.
    if touch.reset {
        state.zoom = 1.0;
    }
    state.zoom = (state.zoom * touch.zoom).clamp(1.0, max_zoom(ui, state));
    state.pan += touch.pan;
    if let Some(to) = touch.pan_to {
        state.pan = to;
    }
    if state.zoom <= 1.0 {
        state.pan = Vec2::ZERO;
    }
    state.pan = state.pan.clamp(Vec2::splat(-0.5), Vec2::splat(0.5));
}

/// The most the photo can be zoomed in: 800%, eight screen pixels to a
/// pixel of the developed picture (and never less than 16 times the fit).
fn max_zoom(ui: &Ui, state: &AppState) -> f32 {
    match state.fit_scale {
        Some(fit) if fit > 0.0 => (8.0 / (fit * ui.ctx().pixels_per_point())).max(16.0),
        _ => 16.0,
    }
}

/// What the mouse did on one copy this frame.
#[derive(Clone, Copy)]
struct Touch {
    clicked: bool,
    /// Multiply the zoom by this.
    zoom: f32,
    /// Add this to the position.
    pan: Vec2,
    /// Double-click: back to the whole photo.
    reset: bool,
    /// Screen points per pixel of the photo at zoom 1, if a photo was drawn.
    fit: Option<f32>,
    /// Set the position to this (from the navigator).
    pan_to: Option<Vec2>,
}

impl Default for Touch {
    fn default() -> Self {
        Touch { clicked: false, zoom: 1.0, pan: Vec2::ZERO, reset: false, fit: None, pan_to: None }
    }
}

/// Splits `area` into one cell per copy. Two copies go side by side or one
/// above the other, whichever shows a photo of this shape larger.
fn arrange(area: Rect, copies: usize, photo: Vec2) -> Vec<Rect> {
    const GAP: f32 = 4.0;
    let grid = |columns: usize, rows: usize| -> Vec<Rect> {
        let cell = Vec2::new(
            (area.width() - GAP * (columns as f32 - 1.0)) / columns as f32,
            (area.height() - GAP * (rows as f32 - 1.0)) / rows as f32,
        );
        (0..rows)
            .flat_map(|row| (0..columns).map(move |column| (row, column)))
            .map(|(row, column)| {
                let min = area.min + Vec2::new(column as f32 * (cell.x + GAP), row as f32 * (cell.y + GAP));
                Rect::from_min_size(min, cell)
            })
            .collect()
    };
    // How large the photo comes out in a cell of this size.
    let scale = |cell: Vec2| (cell.x / photo.x).min(cell.y / photo.y);
    match copies {
        16 => grid(4, 4),
        9 => grid(3, 3),
        4 => grid(2, 2),
        2 => {
            let (beside, stacked) = (grid(2, 1), grid(1, 2));
            if scale(beside[0].size()) >= scale(stacked[0].size()) {
                beside
            } else {
                stacked
            }
        }
        _ => grid(1, 1),
    }
}

/// The toolbar above the photos. Its groups of buttons stay on one line;
/// those that do not fit go into a "»" menu at its end (craft-ui's
/// `fit_toolbar` decides which), so no button is ever out of reach.
fn header(ui: &mut Ui, state: &mut AppState) {
    let Some(key) = state.current_key() else { return };
    const GROUPS: usize = 5;
    const SPACING: f32 = 12.0;
    const OVERFLOW_WIDTH: f32 = 34.0;
    // Each group's width as last drawn (a guess until then).
    let widths_id = egui::Id::unique("toolbar_group_widths");
    let mut widths: [f32; GROUPS] = ui.data(|d| d.get_temp(widths_id)).unwrap_or([150.0; GROUPS]);

    ui.horizontal(|ui| {
        let name = key.raf.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        ui.strong(&name);
        let available = (ui.available_width() - 8.0).max(0.0);
        let fit = craft_ui::layout::fit_toolbar(&widths, available, SPACING, OVERFLOW_WIDTH);
        let (shown, overflow): (Vec<usize>, Vec<usize>) = match &fit {
            Some(fit) => (fit.shown.iter().map(|(i, _)| *i).collect(), fit.overflow.clone()),
            // Not even room for the "»" button: everything goes in the menu.
            None => (Vec::new(), (0..GROUPS).collect()),
        };
        for index in shown {
            ui.separator();
            let start = ui.cursor().left();
            ui.scope(|ui| toolbar_group(ui, state, &key, index));
            widths[index] = (ui.cursor().left() - start - ui.spacing().item_spacing.x).max(1.0);
        }
        if !overflow.is_empty() {
            ui.separator();
            ui.menu_button("»", |ui| {
                for index in &overflow {
                    ui.horizontal(|ui| toolbar_group(ui, state, &key, *index));
                }
            })
            .response
            .on_hover_text("More buttons that do not fit on this line.");
        }
    });
    ui.data_mut(|d| d.insert_temp(widths_id, widths));
}

/// One group of toolbar buttons.
fn toolbar_group(ui: &mut Ui, state: &mut AppState, key: &crate::events::PreviewKey, index: usize) {
    let developed = state.developed_for(key).is_some();
    let developing = state.developing.contains(key);
    let ready = state.camera.ready();
    match index {
        0 => {
            ui.label("Copies");
            for count in [1usize, 2, 4, 9, 16] {
                let label = count.to_string();
                let hover = match count {
                    1 => "Show the photo once.",
                    2 => "Show two copies, each with its own recipe.",
                    4 => "Show four copies (2×2), each with its own recipe.",
                    9 => "Show nine copies (3×3), each with its own recipe. Only the copy you change is developed again.",
                    _ => "Show sixteen copies (4×4), each with its own recipe. Only the copy you change is developed again.",
                };
                if ui.selectable_label(state.copies == count, label).on_hover_text(hover).clicked() {
                    state.set_copies(count);
                }
            }
        }
        1 => {
            if !developed && !developing {
                let develop = ui.add_enabled(ready, egui::Button::new("Develop"));
                if develop.on_disabled_hover_text("Connect the camera to develop.").clicked() {
                    state.request_preview();
                }
            }
            if ui.button("⟲").on_hover_text("Turn a quarter turn to the left").clicked() {
                state.turn_selected(|o| o.rotated_ccw());
            }
            if ui.button("⟳").on_hover_text("Turn a quarter turn to the right").clicked() {
                state.turn_selected(|o| o.rotated_cw());
            }
            if ui.button("↔").on_hover_text("Flip left to right").clicked() {
                state.turn_selected(|o| o.flipped_horizontally());
            }
            if ui.button("↕").on_hover_text("Flip top to bottom").clicked() {
                state.turn_selected(|o| o.flipped_vertically());
            }
        }
        2 => {
            let export_hint = if state.copies > 1 {
                "Export the highlighted copy at full size."
            } else {
                "Export the photo at full size."
            };
            let export = ui.add_enabled(ready, egui::Button::new("Export JPEG…"));
            if export.on_hover_text(export_hint).on_disabled_hover_text("Connect the camera to export.").clicked() {
                state.export_selected();
            }
            let cropped = state.crop_of(&key.raf).is_some();
            if ui
                .button(if cropped { "Crop ✔" } else { "Crop" })
                .on_hover_text("Crop and straighten. The RAF is not changed; previews and exports are cut to the frame.")
                .clicked()
            {
                state.crop_edit = Some(super::crop::CropEdit::start(key.raf.clone(), state.crop_of(&key.raf)));
                state.zoom = 1.0;
                state.pan = Vec2::ZERO;
            }
        }
        3 => {
            if let Some(stars) = super::crop::stars_row(ui, state.stars_of(&key.raf)) {
                state.set_stars(&key.raf, stars);
            }
            marks_row(ui, state, &key.raf);
        }
        _ => {
            if ui
                .add_enabled(state.zoom > 1.0, egui::Button::new("Fit"))
                .on_hover_text("Show the whole photo. Double-clicking the photo does the same.")
                .clicked()
            {
                state.zoom = 1.0;
                state.pan = Vec2::ZERO;
            }
            if ui
                .button("1:1")
                .on_hover_text("One pixel of the preview per screen pixel. Scroll over the photo to zoom, drag to move around.")
                .clicked()
            {
                if let Some(fit) = state.fit_scale {
                    state.zoom = (1.0 / (fit * ui.ctx().pixels_per_point())).clamp(1.0, 16.0);
                }
            }
            if state.zoom > 1.0 {
                ui.label(egui::RichText::new(format!("×{:.1}", state.zoom)).weak());
            }
            if state.exporting > 0 {
                ui.spinner();
                ui.label("Exporting…");
            }
        }
    }
}

/// The photo's colour label, reject and export marks, and its own exposure.
pub fn marks_row(ui: &mut Ui, state: &mut AppState, raf: &std::path::Path) {
    let note = state.note_of(raf);
    ui.spacing_mut().item_spacing.x = 3.0;
    for label in crate::photo::Label::ALL {
        let [r, g, b] = label.rgb();
        let on = note.label == Some(label);
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::click());
        let colour = Color32::from_rgb(r, g, b);
        if on {
            ui.painter().circle_filled(rect.center(), 6.0, colour);
            ui.painter().circle_stroke(rect.center(), 6.5, Stroke::new(1.5, ui.visuals().text_color()));
        } else {
            ui.painter().circle_stroke(rect.center(), 5.0, Stroke::new(1.5, colour));
        }
        if response.on_hover_text(format!("{} label", label.name())).clicked() {
            state.toggle_label(raf, label);
        }
    }
    ui.add_space(4.0);
    if ui.selectable_label(note.rejected, "✕").on_hover_text("Reject (X)").clicked() {
        state.change_marks(raf, |m| m.rejected = !m.rejected);
    }
    if ui.selectable_label(note.export_mark, "⇪").on_hover_text("Mark for export (E): File → Batch export can export just the marked photos.").clicked() {
        state.change_marks(raf, |m| m.export_mark = !m.export_mark);
    }
    ui.add_space(4.0);
    if ui.small_button("−").on_hover_text("This photo's own exposure: ⅓ stop darker ([)").clicked() {
        state.nudge_exposure(raf, -1);
    }
    let text = if note.exposure_thirds == 0 { "±0".to_string() } else { xrp_recipes::settings::exposure_label(note.exposure_thirds).replace(" EV", "") };
    ui.label(text).on_hover_text("This photo's own exposure, on top of any recipe's. Every look of the photo gets it, and exports too.");
    if ui.small_button("+").on_hover_text("⅓ stop brighter (])").clicked() {
        state.nudge_exposure(raf, 1);
    }
}

/// Draws one copy of the photo in `cell`, with its label, and reports what
/// the mouse did there: click to highlight, wheel to zoom, drag to move
/// around, double-click to see the whole photo again.
fn copy(ui: &mut Ui, state: &mut AppState, index: usize, cell: Rect) -> Touch {
    let mut touch = Touch::default();
    let Some(key) = state.key_of(index) else { return touch };
    let orientation = state.orientation_of(&key.raf);
    let response = ui.interact(cell, egui::Id::unique("preview_copy").with(index), Sense::click_and_drag());
    let picture = cell.shrink(6.0);
    let view = View { zoom: state.zoom, pan: state.pan };
    let crop = state.crop_of(&key.raf);
    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            touch.zoom = (scroll / 240.0).exp();
        }
    }
    if response.dragged() && state.zoom > 1.0 {
        touch.pan = response.drag_delta() / (picture.size() * state.zoom);
    }
    touch.reset = response.double_clicked();

    // The camera's version if it has been made, otherwise the picture stored
    // in the file, which shows the original look. While the peek key is
    // held, the original; for RAW+JPEG shots it can be the camera's JPEG.
    // While a changed look is being developed, the copy keeps showing the
    // camera's previous picture (labelled as such) rather than flashing back
    // to the picture stored in the file, which could be mistaken for the
    // result of the change.
    if let Some(texture) = state.developed_for(&key).cloned() {
        state.hold(index, key.clone(), texture);
    }
    let held = if state.developed_for(&key).is_none() { state.held_for(index, &key).cloned() } else { None };
    let developed = state.developed_for(&key).or(held.as_ref().map(|(_, t)| t));
    let showing_previous = held.is_some();
    let original = original_texture(state, &key.raf);
    let showing_developed = developed.is_some() && !(state.peek && index == state.active_copy) && !(key.recipe.is_none() && state.camera_jpeg_view && camera_jpeg(state, &key.raf).is_some());
    let shown = if showing_developed { developed } else { original };
    let overlay = state.zebras.then(|| {
        if showing_developed {
            state.clipping_for(held.as_ref().map(|(k, _)| k).unwrap_or(&key))
        } else {
            state.clipping_for(&crate::state::AppState::embedded_key(&key.raf))
        }
    }).flatten();
    let mut painted: Option<Painted> = None;
    match shown {
        Some(texture) => painted = paint_fitted_with_border(ui, picture, texture, orientation, crop, state.border, view, overlay),
        None => {
            if let Some((path, Slot::Missing)) = &state.embedded {
                if path == &key.raf {
                    ui.painter().text(
                        picture.center(),
                        egui::Align2::CENTER_CENTER,
                        "This file has no embedded preview.",
                        egui::FontId::proportional(14.0),
                        ui.visuals().weak_text_color(),
                    );
                }
            }
        }
    }
    touch.fit = painted.map(|p| p.fit);
    if state.peek && index == state.active_copy {
        label_top(ui, cell, "Original (peek)");
    }
    // The navigator: where the zoomed view is, on a small copy of the photo.
    if let (Some(p), Some(texture), true) = (painted, shown, state.zoom > 1.0 && index == state.active_copy) {
        if let Some(to) = navigator(ui, cell, texture, orientation, crop, state, p, picture) {
            touch.pan_to = Some(to);
        }
    }

    // The label: which recipe is on this copy, and what state it is in.
    let look = state.look_name_of(index);
    let error = state.develop_errors.iter().find(|(k, _)| k == &key).map(|(_, m)| m.as_str());
    let status = if developed.is_some() && !showing_previous {
        None
    } else if state.developing.contains(&key) {
        Some(if showing_previous { "previous render · developing…" } else { "developing…" })
    } else if error.is_some() {
        Some(if showing_previous { "previous render · failed" } else { "failed" })
    } else if showing_previous {
        Some("previous render · not developed yet")
    } else if key.recipe.is_some() {
        Some("not developed yet")
    } else {
        None
    };
    let text = match status {
        Some(status) => format!("{look} · {status}"),
        None => look,
    };
    label(ui, cell, &text, error.is_some());
    if let Some(message) = error {
        response.clone().on_hover_text(message);
    }

    // With several copies, mark the one that recipes apply to.
    if state.copies > 1 {
        let active = index == state.active_copy;
        let visuals = ui.visuals();
        let stroke = if active {
            // White shows best on a dark background; the accent on a light one.
            let colour = if visuals.dark_mode { visuals.selection.stroke.color } else { visuals.selection.bg_fill };
            Stroke::new(2.0, colour)
        } else if response.hovered() {
            Stroke::new(1.0, Color32::from_gray(120))
        } else {
            visuals.widgets.noninteractive.bg_stroke
        };
        ui.painter().rect_stroke(cell, 3.0, stroke, StrokeKind::Inside);
    }
    touch.clicked = response.clicked();
    touch
}

/// The picture of the original look: the camera's JPEG of a RAW+JPEG shot
/// when that is asked for and ready, otherwise the embedded picture.
fn original_texture<'a>(state: &'a AppState, raf: &std::path::Path) -> Option<&'a egui::TextureHandle> {
    if state.camera_jpeg_view {
        if let Some(t) = camera_jpeg(state, raf) {
            return Some(t);
        }
    }
    match &state.embedded {
        Some((path, Slot::Ready(texture))) if path == raf => Some(texture),
        _ => None,
    }
}

fn camera_jpeg<'a>(state: &'a AppState, raf: &std::path::Path) -> Option<&'a egui::TextureHandle> {
    match &state.camera_jpeg {
        Some((path, Slot::Ready(texture))) if path == raf => Some(texture),
        _ => None,
    }
}

/// A small copy of the photo in the corner with a frame where the zoomed
/// view is; clicking or dragging on it moves the view there. Returns the
/// new position, if it was moved.
#[allow(clippy::too_many_arguments)]
fn navigator(
    ui: &mut Ui,
    cell: Rect,
    texture: &egui::TextureHandle,
    orientation: crate::orientation::Orientation,
    crop: Option<crate::photo::Crop>,
    state: &AppState,
    painted: Painted,
    picture: Rect,
) -> Option<Vec2> {
    let photo = painted.shown;
    if photo.x <= 0.0 || photo.y <= 0.0 {
        return None;
    }
    let side = 150.0f32.min(cell.width() * 0.3);
    let size = if photo.x >= photo.y { Vec2::new(side, side * photo.y / photo.x) } else { Vec2::new(side * photo.x / photo.y, side) };
    let area = Rect::from_min_size(cell.right_bottom() - size - Vec2::splat(12.0), size);
    ui.painter().rect_filled(area.expand(3.0), 3.0, Color32::from_black_alpha(200));
    super::paint_fitted_with_border(ui, area, texture, orientation, crop, crate::border::Border::default(), View::default(), None);
    // The part shown: the cell's size over the zoomed photo's, centred where the view looks.
    let ratio = picture.size() / photo;
    let centre = Vec2::splat(0.5) - state.pan * ratio;
    let half = (ratio / state.zoom * 0.5).min(Vec2::splat(0.5));
    let frame = Rect::from_min_max(area.min + (centre - half) * area.size(), area.min + (centre + half) * area.size()).intersect(area);
    ui.painter().rect_stroke(frame, 1.0, Stroke::new(1.5, Color32::WHITE), StrokeKind::Middle);
    let response = ui.interact(area, egui::Id::unique("preview_navigator"), Sense::click_and_drag());
    let at = response.interact_pointer_pos().filter(|_| response.clicked() || response.dragged())?;
    let fraction = (at - area.min) / area.size();
    Some((Vec2::splat(0.5) - fraction) / ratio)
}

/// A small text plate at the top of a copy.
fn label_top(ui: &Ui, cell: Rect, text: &str) {
    let font = egui::FontId::proportional(12.0);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, Color32::from_gray(240));
    let padding = Vec2::new(7.0, 3.0);
    let plate = Rect::from_min_size(egui::pos2(cell.left() + 10.0, cell.top() + 10.0), galley.size() + padding * 2.0);
    ui.painter().rect_filled(plate, 4.0, Color32::from_black_alpha(190));
    ui.painter().galley(plate.min + padding, galley, Color32::from_gray(240));
}

/// A small text plate in the lower left corner of a copy.
fn label(ui: &Ui, cell: Rect, text: &str, warning: bool) {
    let font = egui::FontId::proportional(12.0);
    let colour = if warning { ui.visuals().warn_fg_color } else { Color32::from_gray(235) };
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, colour);
    let padding = Vec2::new(7.0, 3.0);
    let size = galley.size() + padding * 2.0;
    let min = egui::pos2(cell.left() + 10.0, cell.bottom() - 10.0 - size.y);
    let plate = Rect::from_min_size(min, size);
    ui.painter().rect_filled(plate, 4.0, Color32::from_black_alpha(190));
    ui.painter().galley(plate.min + padding, galley, colour);
}

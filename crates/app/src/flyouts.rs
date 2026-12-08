//! The flyouts: a thin strip down the left edge of the window with one tab
//! per flyout. Pointing at a tab opens its flyout over the screen; moving the
//! mouse away closes it again after a moment.
//!
//! To add a flyout: add a variant to [`Flyout`], list it in [`Flyout::ALL`],
//! and fill in its `label`, `hint`, `close_after`, `place` and the match in
//! [`content`]. The strip makes room for it on its own.

use std::f32::consts::FRAC_PI_2;

use eframe::egui::{self, Align2, Pos2, Rect, Sense, Ui, Vec2};

use crate::dock::{self, Panel};
use crate::state::AppState;

/// Width of the strip.
pub const STRIP_WIDTH: f32 = 26.0;
/// How long the mouse rests on a tab before its flyout opens, so that
/// passing over the strip on the way somewhere else does not open one.
const HOVER_DELAY: f64 = 0.25;
/// Width of the Info, Camera and Log flyout.
const DETAILS_WIDTH: f32 = 330.0;
/// Size of the Histogram flyout.
const HISTOGRAM_SIZE: Vec2 = Vec2::new(320.0, 230.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flyout {
    /// The photo browser, over the whole window.
    Photos,
    /// Info, Camera with Camera Slots, and Log.
    Details,
    /// The histogram of the highlighted copy.
    Histogram,
}

impl Flyout {
    /// Every flyout, top to bottom in the strip.
    pub const ALL: [Flyout; 3] = [Flyout::Photos, Flyout::Details, Flyout::Histogram];

    /// The text written down its tab.
    fn label(self) -> &'static str {
        match self {
            Flyout::Photos => "Photos",
            Flyout::Details => "Info · Camera · Log",
            Flyout::Histogram => "Histogram",
        }
    }

    /// Seconds after the mouse leaves before it closes.
    fn close_after(self) -> f64 {
        match self {
            Flyout::Photos => 0.5,
            Flyout::Details | Flyout::Histogram => 2.5,
        }
    }

    /// Where it opens: `room` is the window below the title bar, right of
    /// the strip; `tab` is its tab in the strip.
    fn place(self, room: Rect, tab: Rect) -> Rect {
        match self {
            Flyout::Photos => room,
            Flyout::Details => Rect::from_min_size(room.min, Vec2::new(DETAILS_WIDTH.min(room.width()), room.height())),
            Flyout::Histogram => {
                let size = HISTOGRAM_SIZE.min(room.size());
                let top = tab.top().clamp(room.top(), room.bottom() - size.y);
                Rect::from_min_size(Pos2::new(room.left(), top), size)
            }
        }
    }
}

/// Which flyout is open, and the timing that opens and closes them.
#[derive(Default)]
pub struct Flyouts {
    open: Option<Flyout>,
    /// The tab under the mouse, and since when.
    resting: Option<(Flyout, f64)>,
    /// When the mouse left the open flyout.
    left_at: Option<f64>,
    /// Closed during this frame: one more frame is needed to show it gone.
    closed: bool,
}

/// What the flyouts ask of the app.
#[derive(Default)]
pub struct Outcome {
    /// The Photos panel's Undock button was pressed.
    pub undock: bool,
}

impl Flyouts {
    pub fn close(&mut self) {
        self.open = None;
        self.left_at = None;
        self.closed = true;
    }

    /// Draws the strip down the left of `ui`, and the open flyout over the
    /// rest. `photos_docked` is false while Photos is a window of its own,
    /// which hides its tab.
    pub fn show(&mut self, ui: &mut Ui, state: &mut AppState, photos_docked: bool) -> Outcome {
        let mut outcome = Outcome::default();
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let tabs: Vec<Flyout> = Flyout::ALL.into_iter().filter(|f| photos_docked || *f != Flyout::Photos).collect();
        if self.open.is_some_and(|f| !tabs.contains(&f)) {
            self.close();
        }

        // The strip and its tabs.
        let mut tab_rects = Vec::new();
        let mut pointed = None;
        let strip = egui::Panel::left("flyout_strip").resizable(false).exact_size(STRIP_WIDTH).show(ui, |ui| {
            let column = ui.max_rect();
            let height = column.height() / tabs.len().max(1) as f32;
            for (i, &flyout) in tabs.iter().enumerate() {
                let rect = Rect::from_min_size(Pos2::new(column.left(), column.top() + i as f32 * height), Vec2::new(column.width(), height));
                let response = ui.interact(rect, egui::Id::unique("flyout_tab").with(i), Sense::click());
                if response.hovered() {
                    pointed = Some(flyout);
                }
                if response.clicked() {
                    // A click opens at once, or closes what is open.
                    if self.open == Some(flyout) {
                        self.close();
                    } else {
                        self.open = Some(flyout);
                        self.left_at = None;
                    }
                }
                paint_tab(ui, rect, flyout, self.open == Some(flyout), response.hovered(), i > 0);
                tab_rects.push((flyout, rect));
            }
        });
        let strip_rect = strip.response.rect;

        // Resting on a tab opens its flyout.
        match pointed {
            Some(flyout) if self.open != Some(flyout) => {
                let since = match self.resting {
                    Some((f, since)) if f == flyout => since,
                    _ => now,
                };
                self.resting = Some((flyout, since));
                if now - since >= HOVER_DELAY {
                    self.open = Some(flyout);
                    self.left_at = None;
                } else {
                    ctx.request_repaint_after(wait(since + HOVER_DELAY - now));
                }
            }
            _ => self.resting = None,
        }

        let Some(flyout) = self.open else {
            if std::mem::take(&mut self.closed) {
                ctx.request_repaint();
            }
            return outcome;
        };
        let room = Rect::from_min_max(Pos2::new(strip_rect.right(), strip_rect.top()), ui.max_rect().right_bottom());
        let tab = tab_rects.iter().find(|(f, _)| *f == flyout).map(|(_, r)| *r).unwrap_or(strip_rect);
        let place = flyout.place(room, tab);

        let shown = egui::Area::new(egui::Id::unique("flyout"))
            .order(egui::Order::Foreground)
            .fixed_pos(place.min)
            .constrain(false)
            .show(&ctx, |ui| {
                let frame = egui::Frame::new()
                    .fill(ui.visuals().panel_fill)
                    .stroke(ui.visuals().window_stroke)
                    .shadow(ui.visuals().popup_shadow)
                    .inner_margin(8);
                frame.show(ui, |ui| {
                    let inner = place.size() - Vec2::splat(16.0);
                    ui.set_min_size(inner);
                    ui.set_max_size(inner);
                    content(ui, state, flyout, &mut outcome);
                });
            });
        let flyout_rect = shown.response.rect;

        // Closing: on a double-click in Photos, on Esc, or a moment after the
        // mouse leaves (an open menu or a drag inside counts as staying).
        // `None` once the mouse has left the window altogether.
        let pointer = ctx.input(|i| i.pointer.hover_pos());
        let inside = pointer.is_some_and(|p| flyout_rect.contains(p) || strip_rect.contains(p))
            || ctx.any_popup_open()
            || ctx.dragged_id().is_some();
        let escape = !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if (flyout == Flyout::Photos && state.photo_double_clicked) || escape || outcome.undock {
            self.close();
        } else if inside {
            self.left_at = None;
        } else {
            let left = *self.left_at.get_or_insert(now);
            if now - left >= flyout.close_after() {
                self.close();
            } else {
                ctx.request_repaint_after(wait(left + flyout.close_after() - now));
            }
        }
        if std::mem::take(&mut self.closed) {
            ctx.request_repaint();
        }
        outcome
    }
}

/// A repaint delay a little past `seconds`, so the time has surely passed.
fn wait(seconds: f64) -> std::time::Duration {
    std::time::Duration::from_secs_f64(seconds.max(0.0) + 0.03)
}

/// One tab: its name written upwards, highlighted when open or pointed at.
fn paint_tab(ui: &Ui, rect: Rect, flyout: Flyout, open: bool, hovered: bool, divider: bool) {
    let visuals = ui.visuals();
    let painter = ui.painter();
    if open {
        painter.rect_filled(rect.shrink(1.0), 3.0, visuals.selection.bg_fill);
    } else if hovered {
        painter.rect_filled(rect.shrink(1.0), 3.0, visuals.widgets.hovered.weak_bg_fill);
    }
    if divider {
        painter.hline(rect.x_range().shrink(4.0), rect.top(), visuals.widgets.noninteractive.bg_stroke);
    }
    let colour = if open { visuals.selection.stroke.color } else if hovered { visuals.strong_text_color() } else { visuals.text_color() };
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley = painter.layout_no_wrap(flyout.label().to_string(), font, colour);
    // Turned a quarter anticlockwise, reading upwards, centred in the tab.
    // The position is the unturned text's top-left corner; it turns about its centre.
    let corner = rect.center() - galley.size() / 2.0;
    let text = egui::epaint::TextShape::new(corner, galley, colour).with_angle_and_anchor(-FRAC_PI_2, Align2::CENTER_CENTER);
    painter.add(text);
}

/// What a flyout shows.
fn content(ui: &mut Ui, state: &mut AppState, flyout: Flyout, outcome: &mut Outcome) {
    match flyout {
        Flyout::Photos => {
            ui.horizontal(|ui| {
                dock::heading(ui, Panel::Library);
                ui.weak("Double-click a photo to choose it and close.");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    outcome.undock = ui
                        .small_button("Undock")
                        .on_hover_text("Show the photo list in a window of its own, which can go on another monitor and stays open.")
                        .clicked();
                });
            });
            dock::show_panel(Panel::Library, ui, state);
        }
        Flyout::Details => details(ui, state),
        Flyout::Histogram => {
            ui.label(egui::RichText::new(format!("Histogram · {}", state.look_name_of(state.active_copy))).strong());
            let size = Vec2::new(ui.available_width(), (ui.available_height() - 24.0).max(60.0));
            match state.shown_histogram() {
                Some(histogram) => {
                    let histogram = histogram.clone();
                    crate::histogram::draw(ui, &histogram, size);
                    let (high, low) = histogram.clipped();
                    ui.weak(format!("Clipped: highlights {:.1} %, shadows {:.1} %", high * 100.0, low * 100.0));
                }
                None => {
                    ui.allocate_ui(size, |ui| {
                        ui.centered_and_justified(|ui| crate::panels::hint(ui, "No picture yet."));
                    });
                }
            }
        }
    }
}

/// Info, Camera with Camera Slots, and Log, one above the other, each given
/// a fixed share of the height and scrolling within it.
fn details(ui: &mut Ui, state: &mut AppState) {
    const GAP: f32 = 10.0;
    let total = ui.available_height() - 2.0 * GAP;
    let width = ui.available_width();
    let section = |ui: &mut Ui, share: f32, add: &mut dyn FnMut(&mut Ui)| {
        let height = (total * share).max(40.0);
        ui.allocate_ui_with_layout(egui::vec2(width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_min_height(height);
            ui.set_max_height(height);
            add(ui);
        });
    };
    section(ui, 0.30, &mut |ui| {
        dock::heading(ui, Panel::Info);
        dock::show_panel(Panel::Info, ui, state);
    });
    ui.separator();
    section(ui, 0.50, &mut |ui| {
        egui::ScrollArea::vertical().id_salt("camera_scroll").auto_shrink(false).show(ui, |ui| {
            dock::heading(ui, Panel::Camera);
            dock::show_panel(Panel::Camera, ui, state);
            ui.add_space(6.0);
            ui.separator();
            dock::heading(ui, Panel::CameraSlots);
            dock::show_panel(Panel::CameraSlots, ui, state);
        });
    });
    ui.separator();
    section(ui, 0.20, &mut |ui| {
        dock::heading(ui, Panel::Log);
        dock::show_panel(Panel::Log, ui, state);
    });
}

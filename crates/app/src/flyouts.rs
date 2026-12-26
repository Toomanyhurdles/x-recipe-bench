//! The TMB (thin menu bar): a thin bar down the left edge of the window
//! with one tab per flyout, bunched at the top like browser tabs turned on
//! their side. Resting the mouse on a tab opens its flyout over the screen;
//! moving away closes it again after a moment. A flyout can be pinned, which
//! keeps it open as a panel beside the bar and moves the preview aside.
//!
//! Keys: F1–F4 open and close the flyouts; Esc closes the open one.
//!
//! To add a flyout: add a variant to [`Flyout`], list it in [`Flyout::ALL`],
//! and fill in its `label`, `key`, `width`, icon and the match in
//! [`content`]. The bar makes room for it on its own.

use std::f32::consts::FRAC_PI_2;

use eframe::egui::{self, Align2, Color32, CornerRadius, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};
use serde::{Deserialize, Serialize};

use crate::dock::{self, Panel};
use crate::state::{AppState, CameraStatus};

/// Width of the bar.
pub const BAR_WIDTH: f32 = 28.0;
/// Space between tabs.
const TAB_GAP: f32 = 4.0;
/// Size of the icon at the top of each tab.
const ICON: f32 = 14.0;
/// Size of the histogram graph.
const HISTOGRAM_GRAPH: Vec2 = Vec2::new(640.0, 460.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flyout {
    /// The photo browser, over the whole window.
    Photos,
    /// Info, Camera and Log.
    Details,
    /// The camera's custom slots.
    Slots,
    /// The histogram of the highlighted copy.
    Histogram,
}

impl Flyout {
    /// Every flyout, top to bottom in the bar.
    pub const ALL: [Flyout; 4] = [Flyout::Photos, Flyout::Details, Flyout::Slots, Flyout::Histogram];

    /// The text written down its tab.
    fn label(self) -> &'static str {
        match self {
            Flyout::Photos => "Photos",
            Flyout::Details => "Info · Camera · Log",
            Flyout::Slots => "Camera Slots",
            Flyout::Histogram => "Histogram",
        }
    }

    /// The key that opens and closes it.
    fn key(self) -> egui::Key {
        match self {
            Flyout::Photos => egui::Key::F1,
            Flyout::Details => egui::Key::F2,
            Flyout::Slots => egui::Key::F3,
            Flyout::Histogram => egui::Key::F4,
        }
    }

    /// How wide it opens; `None` for a share of the room (Photos, see `place`).
    fn width(self) -> Option<f32> {
        match self {
            Flyout::Photos => None,
            Flyout::Details | Flyout::Slots => Some(330.0),
            Flyout::Histogram => Some(HISTOGRAM_GRAPH.x + 18.0),
        }
    }

    /// Seconds after the mouse leaves before it closes.
    fn close_after(self, timing: &Timing) -> f64 {
        match self {
            Flyout::Photos => timing.photos_close_after as f64,
            _ => timing.close_after as f64,
        }
    }

    /// Where it opens: `room` is the space right of the bar (and of a pinned
    /// panel), `tab` its tab in the bar. Photos takes 75% of the room's
    /// width, or all of it when `full` (its Full width button).
    fn place(self, room: Rect, tab: Rect, full: bool) -> Rect {
        match self {
            Flyout::Photos if !full => Rect::from_min_size(room.min, Vec2::new(room.width() * PHOTOS_SHARE, room.height())),
            Flyout::Histogram => {
                // As tall as the graph needs, level with its tab where it fits.
                let size = Vec2::new(HISTOGRAM_GRAPH.x + 18.0, HISTOGRAM_GRAPH.y + 80.0).min(room.size());
                let top = tab.top().clamp(room.top(), room.bottom() - size.y);
                Rect::from_min_size(Pos2::new(room.left(), top), size)
            }
            _ => match self.width() {
                Some(w) => Rect::from_min_size(room.min, Vec2::new(w.min(room.width()), room.height())),
                None => room,
            },
        }
    }
}

/// How quickly flyouts open and close (Settings → Thin menu bar).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Timing {
    /// Seconds the mouse rests on a tab before its flyout opens.
    pub open_after: f32,
    /// Seconds after the mouse leaves Photos before it closes.
    pub photos_close_after: f32,
    /// The same for the other flyouts.
    pub close_after: f32,
}

impl Default for Timing {
    fn default() -> Self {
        Timing { open_after: 0.25, photos_close_after: 0.5, close_after: 2.5 }
    }
}

/// Which flyout is open or pinned, and the timing that opens and closes them.
#[derive(Default)]
pub struct Flyouts {
    open: Option<Flyout>,
    /// Kept open as a panel beside the bar.
    pinned: Option<Flyout>,
    /// The tab under the mouse, and since when.
    resting: Option<(Flyout, f64)>,
    /// When the mouse left the open flyout.
    left_at: Option<f64>,
    /// Closed during this frame: one more frame is needed to show it gone.
    closed: bool,
    /// Photos is showing at full width. Back to 75% each time it closes.
    photos_full: bool,
}

/// The share of the room's width the Photos flyout opens at.
const PHOTOS_SHARE: f32 = 0.75;

/// What the flyouts ask of the app.
#[derive(Default)]
pub struct Outcome {
    /// The Photos Undock button was pressed.
    pub undock: bool,
    /// The flyout's Pin or Unpin button was pressed.
    pin: bool,
    /// The Photos Full width / 75% width button was pressed.
    full: bool,
}

impl Flyouts {
    /// Pins the histogram beside the bar, or unpins it.
    pub fn toggle_histogram(&mut self) {
        self.pinned = if self.pinned == Some(Flyout::Histogram) { None } else { Some(Flyout::Histogram) };
        self.close();
    }

    pub fn close(&mut self) {
        if self.open.take().is_some() {
            self.closed = true;
        }
        self.left_at = None;
        self.photos_full = false;
    }

    fn open(&mut self, flyout: Flyout, state: &mut AppState) {
        if self.pinned == Some(flyout) {
            return;
        }
        self.open = Some(flyout);
        self.left_at = None;
        if flyout == Flyout::Details {
            state.unseen_problem = false;
        }
    }

    /// Draws the bar down the left of `ui`, a pinned flyout beside it, and
    /// the open flyout over the rest. `photos_docked` is false while Photos
    /// is a window of its own, which hides its tab.
    pub fn show(&mut self, ui: &mut Ui, state: &mut AppState, photos_docked: bool) -> Outcome {
        let mut outcome = Outcome::default();
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let timing = state.flyout_timing;
        let tabs: Vec<Flyout> = Flyout::ALL.into_iter().filter(|f| photos_docked || *f != Flyout::Photos).collect();
        if self.open.is_some_and(|f| !tabs.contains(&f)) {
            self.close();
        }
        if self.pinned.is_some_and(|f| !tabs.contains(&f)) {
            self.pinned = None;
        }

        // F1–F4.
        let typing = ctx.egui_wants_keyboard_input();
        for &flyout in &tabs {
            if !typing && ctx.input(|i| i.key_pressed(flyout.key())) {
                if self.open == Some(flyout) {
                    self.close();
                } else {
                    self.open(flyout, state);
                }
            }
        }

        // The bar and its tabs.
        let marks = Marks::of(state);
        let mut tab_rects = Vec::new();
        let mut pointed = None;
        let bar = egui::Panel::left("tmb").resizable(false).exact_size(BAR_WIDTH).frame(bar_frame(ui)).show(ui, |ui| {
            let column = ui.max_rect();
            let mut top = column.top() + TAB_GAP;
            for (i, &flyout) in tabs.iter().enumerate() {
                let height = tab_height(ui, flyout);
                let rect = Rect::from_min_max(Pos2::new(column.left() + 3.0, top), Pos2::new(column.right(), top + height));
                top += height + TAB_GAP;
                let response = ui.interact(rect, egui::Id::unique("tmb_tab").with(i), Sense::click());
                if response.hovered() {
                    pointed = Some(flyout);
                }
                if response.clicked() {
                    // A click opens at once, or closes what is open.
                    if self.open == Some(flyout) {
                        self.close();
                    } else {
                        self.open(flyout, state);
                    }
                }
                let look = if self.open == Some(flyout) || self.pinned == Some(flyout) {
                    TabLook::Open
                } else if response.hovered() {
                    TabLook::Pointed
                } else {
                    TabLook::Closed
                };
                paint_tab(ui, rect, flyout, look, &marks);
                tab_rects.push((flyout, rect));
            }
            // The bar's inner edge, below the tabs.
            ui.painter().vline(column.right() - 0.5, top..=column.bottom(), ui.visuals().widgets.noninteractive.bg_stroke);
        });
        let bar_rect = bar.response.rect;
        let tab_of = |flyout: Flyout| tab_rects.iter().find(|(f, _)| *f == flyout).map(|(_, r)| *r).unwrap_or(bar_rect);

        // A pinned flyout: a panel beside the bar, which moves the rest aside.
        if let Some(pinned) = self.pinned {
            let mut panel = egui::Panel::left("tmb_pinned").resizable(pinned == Flyout::Photos);
            panel = match pinned.width() {
                Some(w) => panel.exact_size(w),
                // Photos: three columns of thumbnails to begin with, then as dragged.
                None => panel.default_size(3.0 * state.thumbnail_size + 2.0 * crate::panels::GAP.x + 30.0).min_size(150.0),
            };
            let mut pin = false;
            let shown = panel.show(ui, |ui| {
                let mut inner = Outcome::default();
                content(ui, state, pinned, true, false, &mut inner);
                pin = inner.pin;
                outcome.undock |= inner.undock;
            });
            join_tab(&ctx, egui::LayerId::background(), tab_of(pinned), shown.response.rect.left(), ui.visuals());
            if pin {
                self.pinned = None;
            }
        }

        // Resting on a tab opens its flyout, but never while a mouse button
        // is held (dragging a crop edge or a zoomed photo near the bar).
        let held = ctx.input(|i| i.pointer.any_down());
        match pointed {
            Some(flyout) if self.open != Some(flyout) && self.pinned != Some(flyout) && !held => {
                let since = match self.resting {
                    Some((f, since)) if f == flyout => since,
                    _ => now,
                };
                self.resting = Some((flyout, since));
                if now - since >= timing.open_after as f64 {
                    self.open(flyout, state);
                } else {
                    ctx.request_repaint_after(wait(since + timing.open_after as f64 - now));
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
        let room = ui.available_rect_before_wrap();
        let tab = tab_of(flyout);
        let place = flyout.place(room, tab, self.photos_full);

        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("tmb_flyout"));
        let mut inner = Outcome::default();
        let shown = egui::Area::new(layer.id)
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
                    let size = place.size() - Vec2::splat(18.0);
                    ui.set_min_size(size);
                    ui.set_max_size(size);
                    content(ui, state, flyout, false, self.photos_full, &mut inner);
                });
            });
        if inner.full {
            self.photos_full = !self.photos_full;
        }
        outcome.undock |= inner.undock;
        let flyout_rect = shown.response.rect;
        // When the flyout opens right beside the bar, its tab joins it.
        if (flyout_rect.left() - bar_rect.right()).abs() < 1.0 {
            join_tab(&ctx, layer, tab, flyout_rect.left(), &ctx.global_style().visuals);
        }

        if inner.pin {
            self.pinned = Some(flyout);
            self.close();
        }

        // Closing: on a double-click in Photos, on Esc, or a moment after the
        // mouse leaves (an open menu or a drag inside counts as staying).
        // `None` once the mouse has left the window altogether.
        let pointer = ctx.input(|i| i.pointer.hover_pos());
        let inside = pointer.is_some_and(|p| flyout_rect.contains(p) || bar_rect.contains(p))
            || ctx.any_popup_open()
            || ctx.dragged_id().is_some();
        let escape = !typing && ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if (flyout == Flyout::Photos && state.photo_double_clicked) || escape || outcome.undock {
            self.close();
        } else if self.open.is_some() {
            if inside {
                self.left_at = None;
            } else {
                let after = flyout.close_after(&timing);
                let left = *self.left_at.get_or_insert(now);
                if now - left >= after {
                    self.close();
                } else {
                    ctx.request_repaint_after(wait(left + after - now));
                }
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

/// The bar's own background, a shade darker than the panels.
fn bar_frame(ui: &Ui) -> egui::Frame {
    egui::Frame::new().fill(ui.visuals().panel_fill.lerp_to_gamma(ui.visuals().extreme_bg_color, 0.6))
}

/// A tab's height: its icon plus its label (written upwards), with padding.
fn tab_height(ui: &Ui, flyout: Flyout) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let width = ui.painter().layout_no_wrap(flyout.label().to_string(), font, Color32::WHITE).size().x;
    8.0 + ICON + 8.0 + width + 10.0
}

#[derive(Clone, Copy, PartialEq)]
enum TabLook {
    Closed,
    Pointed,
    Open,
}

/// Small coloured marks the tabs carry.
struct Marks {
    /// Info · Camera · Log: the camera connection's colour.
    connection: Color32,
    /// Info · Camera · Log: something went wrong since that flyout was last opened.
    problem: bool,
    /// Camera Slots: a slot already holds the highlighted copy's recipe.
    slot_match: bool,
}

impl Marks {
    fn of(state: &AppState) -> Marks {
        let connection = match &state.camera {
            CameraStatus::Connected { ready: true, .. } => Color32::from_rgb(70, 190, 90),
            CameraStatus::Connected { .. } | CameraStatus::Connecting => Color32::from_rgb(230, 170, 50),
            CameraStatus::Busy { .. } | CameraStatus::Failed(_) => Color32::from_rgb(225, 75, 60),
            _ => Color32::from_gray(120),
        };
        Marks {
            connection,
            problem: state.unseen_problem,
            slot_match: crate::panels::slots::slot_holding_active(state).is_some(),
        }
    }
}

/// One tab, shaped like a browser tab on its side: rounded on the outer
/// (left) side, open on the side its flyout opens from.
fn paint_tab(ui: &Ui, rect: Rect, flyout: Flyout, look: TabLook, marks: &Marks) {
    let visuals = ui.visuals();
    let painter = ui.painter();
    const R: f32 = 6.0;
    let corners = CornerRadius { nw: R as u8, sw: R as u8, ne: 0, se: 0 };
    let (fill, text) = match look {
        TabLook::Open => (visuals.panel_fill, visuals.strong_text_color()),
        TabLook::Pointed => (visuals.widgets.hovered.weak_bg_fill, visuals.strong_text_color()),
        TabLook::Closed => (visuals.widgets.inactive.weak_bg_fill, visuals.text_color()),
    };
    painter.rect_filled(rect, corners, fill);
    let edge = if look == TabLook::Open { visuals.window_stroke } else { visuals.widgets.noninteractive.bg_stroke };
    // The outline on the three outer sides, leaving the inner side open.
    let arc = |centre: Pos2, from: f32| (0..=6).map(move |step| {
        let a = from + FRAC_PI_2 * step as f32 / 6.0;
        Pos2::new(centre.x + R * a.cos(), centre.y - R * a.sin())
    });
    let mut outline = vec![rect.right_top()];
    outline.extend(arc(Pos2::new(rect.left() + R, rect.top() + R), FRAC_PI_2));
    outline.extend(arc(Pos2::new(rect.left() + R, rect.bottom() - R), std::f32::consts::PI));
    outline.push(rect.right_bottom());
    painter.add(Shape::line(outline, edge));
    if look == TabLook::Open {
        // An accent stripe, like the highlight on a browser's current tab.
        let stripe = Rect::from_min_max(Pos2::new(rect.left(), rect.top() + R), Pos2::new(rect.left() + 2.5, rect.bottom() - R));
        painter.rect_filled(stripe, 1.0, visuals.selection.bg_fill);
    } else {
        // The bar's inner edge runs past closed tabs.
        painter.vline(rect.right() - 0.5, rect.y_range(), visuals.widgets.noninteractive.bg_stroke);
    }

    // The icon at the top, with its marks.
    let icon = Rect::from_center_size(Pos2::new(rect.center().x + 1.0, rect.top() + 8.0 + ICON / 2.0), Vec2::splat(ICON));
    paint_icon(painter, icon, flyout, text);
    let dot = |at: Pos2, colour: Color32| {
        painter.circle(at, 3.2, colour, Stroke::new(1.0, fill));
    };
    match flyout {
        Flyout::Details => {
            dot(icon.right_top() + Vec2::new(0.5, -1.0), marks.connection);
            if marks.problem {
                dot(icon.right_bottom() + Vec2::new(0.5, 1.0), Color32::from_rgb(225, 60, 50));
            }
        }
        Flyout::Slots if marks.slot_match => dot(icon.right_top() + Vec2::new(0.5, -1.0), Color32::from_rgb(70, 190, 90)),
        _ => {}
    }

    // The label below the icon, turned a quarter anticlockwise to read upwards.
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley = painter.layout_no_wrap(flyout.label().to_string(), font, text);
    let area = Rect::from_min_max(Pos2::new(rect.left() + 1.0, icon.bottom() + 8.0), Pos2::new(rect.right() + 1.0, rect.bottom() - 10.0));
    // The position is the unturned text's top-left corner; it turns about its centre.
    let corner = area.center() - galley.size() / 2.0;
    painter.add(egui::epaint::TextShape::new(corner, galley, text).with_angle_and_anchor(-FRAC_PI_2, Align2::CENTER_CENTER));
}

/// Draws a flyout's icon with lines, so it needs no special font.
fn paint_icon(painter: &egui::Painter, r: Rect, flyout: Flyout, colour: Color32) {
    let line = Stroke::new(1.3, colour);
    match flyout {
        Flyout::Photos => {
            // A picture: frame, sun and hills.
            let frame = r.shrink2(Vec2::new(0.0, 2.0));
            painter.rect_stroke(frame, 1.5, line, egui::StrokeKind::Inside);
            painter.circle_filled(frame.left_top() + Vec2::new(4.0, 3.5), 1.3, colour);
            let base = frame.bottom() - 1.5;
            let points = vec![
                Pos2::new(frame.left() + 1.5, base),
                Pos2::new(frame.left() + 5.5, frame.top() + 5.0),
                Pos2::new(frame.left() + 8.0, base - 2.0),
                Pos2::new(frame.left() + 10.0, frame.top() + 6.0),
                Pos2::new(frame.right() - 1.5, base),
            ];
            painter.add(Shape::line(points, line));
        }
        Flyout::Details => {
            // An "i" in a circle.
            painter.circle_stroke(r.center(), r.width() / 2.0 - 0.5, line);
            painter.circle_filled(r.center() - Vec2::new(0.0, 3.3), 1.1, colour);
            painter.line_segment([r.center() + Vec2::new(0.0, -0.8), r.center() + Vec2::new(0.0, 3.8)], Stroke::new(1.6, colour));
        }
        Flyout::Slots => {
            // A "C", like the camera's custom-setting positions.
            painter.rect_stroke(r.shrink(0.5), 3.0, line, egui::StrokeKind::Inside);
            painter.text(r.center() + Vec2::new(0.0, 0.5), Align2::CENTER_CENTER, "C", egui::FontId::proportional(10.0), colour);
        }
        Flyout::Histogram => {
            // Three bars of different heights.
            for (i, h) in [0.45, 0.9, 0.6].iter().enumerate() {
                let x = r.left() + 1.0 + i as f32 * 4.5;
                painter.rect_filled(Rect::from_min_max(Pos2::new(x, r.bottom() - r.height() * h), Pos2::new(x + 3.2, r.bottom())), 0.5, colour);
            }
        }
    }
}

/// Paints over the flyout's left border beside its tab, so the tab and the
/// flyout read as one piece, as a browser's current tab does with its page.
fn join_tab(ctx: &egui::Context, layer: egui::LayerId, tab: Rect, edge_x: f32, visuals: &egui::Visuals) {
    let painter = ctx.layer_painter(layer);
    let stroke = visuals.window_stroke.width.max(1.0);
    let join = Rect::from_min_max(Pos2::new(edge_x - 1.0, tab.top() + 0.5 + stroke), Pos2::new(edge_x + stroke + 0.5, tab.bottom() - 0.5 - stroke));
    painter.rect_filled(join, 0.0, visuals.panel_fill);
}

/// What a flyout shows. `pinned`: shown as a panel rather than flying out.
/// `full`: Photos is flying out at full width.
fn content(ui: &mut Ui, state: &mut AppState, flyout: Flyout, pinned: bool, full: bool, outcome: &mut Outcome) {
    // Every flyout starts with a header: its name, and the pin.
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(flyout.label()).strong().color(ui.visuals().weak_text_color()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (text, hint) = if pinned {
                ("Unpin", "Let it fly out from the bar again, over the screen.")
            } else {
                ("Pin", "Keep it open beside the bar; the preview moves aside to make room.")
            };
            if ui.small_button(text).on_hover_text(hint).clicked() {
                outcome.pin = true;
            }
            if flyout == Flyout::Photos {
                outcome.undock = ui
                    .small_button("Undock")
                    .on_hover_text("Show the photo list in a window of its own, which can go on another monitor and stays open.")
                    .clicked();
                if !pinned {
                    let (text, hint) = if full {
                        ("75% width", "Make the photo list narrower again, so the preview shows beside it.")
                    } else {
                        ("Full width", "Let the photo list fill the window. It opens at 75% again next time.")
                    };
                    if ui.small_button(text).on_hover_text(hint).clicked() {
                        outcome.full = true;
                    }
                    ui.weak("Double-click a photo to choose it and close.");
                }
            }
        });
    });
    match flyout {
        Flyout::Photos => dock::show_panel(Panel::Library, ui, state),
        Flyout::Details => details(ui, state),
        Flyout::Slots => {
            egui::ScrollArea::vertical().id_salt("slots_flyout_scroll").auto_shrink(false).show(ui, |ui| {
                dock::show_panel(Panel::CameraSlots, ui, state);
            });
        }
        Flyout::Histogram => {
            ui.label(egui::RichText::new(state.look_name_of(state.active_copy)).strong());
            let size = Vec2::new(ui.available_width().min(HISTOGRAM_GRAPH.x), HISTOGRAM_GRAPH.y.min(ui.available_height() - 24.0).max(60.0));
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

/// Info, Camera and Log, one above the other, each given a fixed share of
/// the height and scrolling within it.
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
    section(ui, 0.40, &mut |ui| {
        dock::heading(ui, Panel::Info);
        dock::show_panel(Panel::Info, ui, state);
    });
    ui.separator();
    section(ui, 0.28, &mut |ui| {
        egui::ScrollArea::vertical().id_salt("camera_scroll").auto_shrink(false).show(ui, |ui| {
            dock::heading(ui, Panel::Camera);
            dock::show_panel(Panel::Camera, ui, state);
        });
    });
    ui.separator();
    section(ui, 0.32, &mut |ui| {
        dock::heading(ui, Panel::Log);
        dock::show_panel(Panel::Log, ui, state);
    });
}

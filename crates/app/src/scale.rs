//! How big the interface is drawn.
//!
//! With automatic scaling on (the default) the app sizes itself from the
//! resolution of the monitor it is on, so the layout looks the same on every
//! monitor: a 1920 × 1080 monitor is the reference, a 2560 × 1440 one draws
//! everything a third bigger, a 1366 × 768 one a little smaller (but never so
//! small that text becomes hard to read). Moving the window to another
//! monitor rescales it. The size setting (Settings, or Ctrl + / Ctrl − /
//! Ctrl 0) makes everything bigger or smaller on top of that.
//!
//! With automatic scaling off, the app follows the system's display scaling,
//! times the size setting.

use eframe::egui;
use serde::{Deserialize, Serialize};

/// The monitor size the layout is designed around.
const REFERENCE: (f32, f32) = (1920.0, 1080.0);
/// Automatic scaling never goes below this, so text stays readable on small
/// screens. At 1366 × 768 this leaves 1607 × 903 units of room, which the
/// layout is checked to fit.
const SMALLEST_AUTO: f32 = 0.85;
/// The size setting's range and step.
pub const SIZES: std::ops::RangeInclusive<f32> = 0.6..=2.0;
const STEP: f32 = 0.1;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scale {
    /// Size from the monitor's resolution.
    pub auto: bool,
    /// Bigger or smaller on top: 1.0 is as designed.
    pub size: f32,
}

impl Default for Scale {
    fn default() -> Self {
        Scale { auto: true, size: 1.0 }
    }
}

impl Scale {
    /// Pixels per unit of the interface, for a monitor `monitor_px` pixels in
    /// size whose system scaling is `native`.
    pub fn pixels_per_point(&self, monitor_px: Option<egui::Vec2>, native: f32) -> f32 {
        let base = match monitor_px.filter(|_| self.auto) {
            Some(px) => (px.x / REFERENCE.0).min(px.y / REFERENCE.1).max(SMALLEST_AUTO)
                // A small, very sharp screen (a laptop set to 200 %) keeps
                // most of the system's scaling, or text would be tiny.
                .max(native * 0.75),
            None => native,
        };
        base * self.size.clamp(*SIZES.start(), *SIZES.end())
    }

    pub fn bigger(&mut self) {
        self.size = (self.size + STEP).min(*SIZES.end());
        self.round();
    }

    pub fn smaller(&mut self) {
        self.size = (self.size - STEP).max(*SIZES.start());
        self.round();
    }

    fn round(&mut self) {
        self.size = (self.size * 100.0).round() / 100.0;
    }

}

/// Applies a [`Scale`] to the window, steadily.
///
/// Changing the size changes how egui measures the window and the monitor,
/// and on a real desktop those measurements can arrive a frame late; a
/// naive "set the size from what we see" then flips back and forth every
/// frame (the screen flickers). So: the monitor is measured in pixels from
/// the system where possible, a new size must be asked for consistently for
/// a moment before it is used, nothing changes for a second after a change,
/// and if the size still keeps changing, automatic sizing gives up for this
/// run and says so in the Log. Changes to the size setting itself apply at once.
#[derive(Default)]
pub struct Scaler {
    /// The zoom wanted, and since when it has been wanted.
    candidate: Option<(f32, f64)>,
    /// When the zoom was last changed, and the recent changes.
    changes: Vec<f64>,
    /// The size setting last applied.
    size: Option<f32>,
    /// Automatic sizing stopped itself (it kept changing).
    gave_up: bool,
    /// The last monitor measurement, and when it was taken.
    monitor: Option<(Option<egui::Vec2>, f64)>,
}

impl Scaler {
    /// Call once a frame. `monitor_px` measures, in pixels, the monitor the
    /// window is on (`None` if the system cannot say). Returns a line for
    /// the Log when something worth knowing happened.
    pub fn apply(&mut self, scale: &Scale, ctx: &egui::Context, monitor_px: impl FnOnce() -> Option<egui::Vec2>) -> Option<String> {
        let now = ctx.input(|i| i.time);
        let native = ctx.native_pixels_per_point().unwrap_or(1.0);
        let setting_changed = self.size != Some(scale.size);
        let mut scale = *scale;
        if self.gave_up {
            scale.auto = false;
        }

        // The monitor, asked for at most twice a second.
        let monitor = match self.monitor {
            Some((m, at)) if now - at < 0.5 => m,
            _ => {
                let m = if scale.auto { monitor_px() } else { None };
                self.monitor = Some((m, now));
                m
            }
        };
        let wanted = scale.pixels_per_point(monitor, native) / native;
        let current = ctx.zoom_factor();
        if (current - wanted).abs() < 0.01 {
            self.candidate = None;
            self.size = Some(scale.size);
            return None;
        }
        let set = |this: &mut Scaler| {
            ctx.set_zoom_factor(wanted);
            this.size = Some(scale.size);
            this.candidate = None;
            this.changes.retain(|t| now - t < 10.0);
            this.changes.push(now);
            ctx.request_repaint();
        };
        let note = match monitor {
            Some(px) => format!("Interface size set to {:.0} % for a {:.0} × {:.0} monitor.", wanted * native * 100.0, px.x, px.y),
            None => format!("Interface size set to {:.0} %.", wanted * native * 100.0),
        };
        if setting_changed {
            set(self);
            return Some(note);
        }
        // Settle: nothing more for a second after a change.
        if let Some(&last) = self.changes.last() {
            if now - last < 1.0 {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(1.05 - (now - last)));
                return None;
            }
        }
        // The same new size must be wanted for a moment.
        match self.candidate {
            Some((z, since)) if (z - wanted).abs() < 0.01 => {
                if now - since < 0.3 {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(0.32 - (now - since)));
                    return None;
                }
            }
            _ => {
                self.candidate = Some((wanted, now));
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(0.32));
                return None;
            }
        }
        set(self);
        // Too many changes in a short time: something is fighting it.
        if scale.auto && self.changes.len() >= 4 {
            self.gave_up = true;
            return Some(format!(
                "{note} Automatic sizing kept changing the size, so it is off until the app is restarted. \
                 Settings → Size on screen can set the size by hand."
            ));
        }
        Some(note)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_monitor() {
        let auto = Scale::default();
        let at = |w: f32, h: f32| auto.pixels_per_point(Some(egui::vec2(w, h)), 1.0);
        assert_eq!(at(1920.0, 1080.0), 1.0);
        assert!((at(2560.0, 1440.0) - 1.333).abs() < 0.01);
        // Small screens stop at the readable minimum.
        assert_eq!(at(1366.0, 768.0), SMALLEST_AUTO);
        // An ultra-wide monitor goes by its height.
        assert_eq!(at(3440.0, 1440.0), at(2560.0, 1440.0));
        // A sharp laptop at 200 % system scaling keeps most of it.
        assert_eq!(auto.pixels_per_point(Some(egui::vec2(2560.0, 1600.0)), 2.0), 1.5);
        // Unknown monitor, or automatic off: the system's scaling.
        assert_eq!(auto.pixels_per_point(None, 1.25), 1.25);
        let off = Scale { auto: false, size: 1.2 };
        assert!((off.pixels_per_point(Some(egui::vec2(2560.0, 1440.0)), 1.0) - 1.2).abs() < 1e-6);
    }

    #[test]
    fn the_size_setting_steps_and_stops() {
        let mut s = Scale::default();
        s.bigger();
        assert_eq!(s.size, 1.1);
        for _ in 0..30 {
            s.smaller();
        }
        assert_eq!(s.size, 0.6);
    }
}

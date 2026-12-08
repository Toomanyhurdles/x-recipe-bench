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

    /// Sets egui's zoom so the interface is drawn at the right size on the
    /// monitor the main window is on. Cheap; called every frame.
    pub fn apply(&self, ctx: &egui::Context) {
        let native = ctx.native_pixels_per_point().unwrap_or(1.0);
        // The monitor's size, which egui gives in the interface's current
        // units: back to pixels with the current scale.
        let now = ctx.pixels_per_point();
        let monitor = ctx.input_for(egui::ViewportId::ROOT, |i| i.viewport().monitor_size).map(|s| s * now);
        let wanted = self.pixels_per_point(monitor, native) / native;
        if (ctx.zoom_factor() - wanted).abs() > 0.005 {
            ctx.set_zoom_factor(wanted);
        }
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

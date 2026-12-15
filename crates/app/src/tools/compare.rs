//! Before and after: the photo as shot beside the photo with the
//! highlighted copy's look, as a split picture, or as an animation where a
//! line wipes from one to the other (GIF).

use super::{ask_save, photo_or_hint, Owner, Purpose, Renders};
use crate::state::AppState;
use crate::textdraw::{draw, width};
use eframe::egui;
use image::RgbImage;

/// The long side of the pictures made, in pixels.
const SIDE: u32 = 1600;
/// The animation's size and length.
const GIF_SIDE: u32 = 800;
const GIF_FRAMES: u32 = 36;

#[derive(Default)]
pub struct Compare {
    pub open: bool,
    before: Option<RgbImage>,
    after: Option<RgbImage>,
    name: String,
    /// Where the split is, as a fraction of the width.
    split: f32,
    pub picture: Option<RgbImage>,
    texture: Option<egui::TextureHandle>,
    message: Option<String>,
}

impl Compare {
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState, renders: &mut Renders) {
        if !self.open {
            return;
        }
        if self.split == 0.0 {
            self.split = 0.5;
        }
        let mut open = self.open;
        super::window(ctx, "Before and after", 720.0).open(&mut open).show(ctx, |ui| {
            ui.label("The photo as shot, and with the highlighted copy's look: split down the middle, or wiping across.");
            let Some(raf) = photo_or_hint(ui, state) else { return };
            let busy = renders.waiting(Owner::Compare) > 0;
            ui.horizontal(|ui| {
                if ui.add_enabled(!busy, egui::Button::new("Make")).clicked() {
                    self.before = None;
                    self.after = None;
                    self.picture = None;
                    self.texture = None;
                    self.message = None;
                    self.name = state.look_name();
                    renders.ask(state, Owner::Compare, 0, &raf, super::for_photo(state, &raf, None), false);
                    renders.ask(state, Owner::Compare, 1, &raf, super::for_photo(state, &raf, state.active_job()), false);
                }
                if busy {
                    ui.spinner();
                }
                if self.before.is_some() && self.after.is_some() {
                    ui.label("Split");
                    if ui.add(egui::Slider::new(&mut self.split, 0.05..=0.95).show_value(false)).changed() {
                        self.update(ctx);
                    }
                    if ui.button("Save picture…").clicked() {
                        let name = format!("{} before and after.jpg", self.name);
                        ask_save(state, Owner::Compare, Purpose::SavePicture, "Save the picture", &name, ("Pictures", &["jpg", "png"]));
                    }
                    if ui.button("Save animation…").on_hover_text("A GIF that wipes from before to after and back.").clicked() {
                        let name = format!("{} before and after.gif", self.name);
                        ask_save(state, Owner::Compare, Purpose::SaveAnimation, "Save the animation", &name, ("GIF animation", &["gif"]));
                    }
                }
            });
            if let Some(message) = &self.message {
                ui.colored_label(ui.visuals().warn_fg_color, message);
            }
            if let Some(texture) = &self.texture {
                super::show_texture(ui, texture, egui::vec2(ui.available_width(), 520.0));
            }
        });
        self.open = open;
    }

    pub fn received(&mut self, ctx: &egui::Context, index: usize, result: Result<RgbImage, String>) {
        match result {
            Ok(picture) => {
                let picture = super::shrink(&picture, SIDE);
                if index == 0 {
                    self.before = Some(picture);
                } else {
                    self.after = Some(picture);
                }
                self.update(ctx);
            }
            Err(e) => self.message = Some(format!("The camera could not develop the photo: {e}")),
        }
    }

    fn update(&mut self, ctx: &egui::Context) {
        let (Some(before), Some(after)) = (&self.before, &self.after) else { return };
        let picture = split(before, after, self.split, Some(("Before", &self.name)));
        self.texture = Some(super::texture(ctx, "before and after", &picture));
        self.picture = Some(picture);
    }

    pub fn save_animation(&mut self, state: &mut AppState, path: &std::path::Path) {
        let (Some(before), Some(after)) = (&self.before, &self.after) else { return };
        // Making the frames takes a few seconds: not on the window's thread.
        let (before, after) = (super::shrink(before, GIF_SIDE), super::shrink(after, GIF_SIDE));
        let (name, path, events) = (self.name.clone(), path.to_path_buf(), state.events.clone());
        state.log("Making the animation…");
        std::thread::spawn(move || {
            let line = match animation(&before, &after, &name)
                .and_then(|bytes| craft_atomic::atomic_write(&path, &bytes).map_err(|e| e.to_string()))
            {
                Ok(()) => format!("Saved {}.", path.display()),
                Err(e) => format!("Could not save the animation: {e}"),
            };
            events.log(line);
        });
    }
}

/// `before` left of the split, `after` right of it, with a line between
/// and, when given, a label on each side.
pub fn split(before: &RgbImage, after: &RgbImage, at: f32, labels: Option<(&str, &str)>) -> RgbImage {
    let (w, h) = (before.width().min(after.width()), before.height().min(after.height()));
    let cut = ((w as f32 * at).round() as u32).clamp(1, w.saturating_sub(1).max(1));
    let mut out = RgbImage::from_fn(w, h, |x, y| if x < cut { *before.get_pixel(x, y) } else { *after.get_pixel(x, y) });
    crate::textdraw::fill(&mut out, cut.saturating_sub(1), 0, 3, h, [255, 255, 255]);
    if let Some((left, right)) = labels {
        let size = (h as f32 / 28.0).clamp(14.0, 40.0);
        let plate = |out: &mut RgbImage, text: &str, x: f32| {
            let tw = width(text, size);
            let (px, py) = (x.max(0.0) as u32, (h as f32 - size * 2.2) as u32);
            for yy in py..(py + (size * 1.6) as u32).min(h) {
                for xx in px..(px + tw as u32 + (size * 0.8) as u32).min(w) {
                    let p = out.get_pixel_mut(xx, yy);
                    for c in 0..3 {
                        p[c] = (p[c] as f32 * 0.35) as u8;
                    }
                }
            }
            draw(out, text, px as f32 + size * 0.4, py as f32 + size * 0.2, size, [245, 245, 245], false);
        };
        plate(&mut out, left, size);
        let right_w = width(right, size) + size * 0.8;
        plate(&mut out, right, w as f32 - right_w - size);
    }
    out
}

/// A GIF in which the split wipes from left to right and back.
pub fn animation(before: &RgbImage, after: &RgbImage, name: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    {
        let mut encoder = image::codecs::gif::GifEncoder::new_with_speed(&mut bytes, 10);
        encoder.set_repeat(image::codecs::gif::Repeat::Infinite).map_err(|e| e.to_string())?;
        for i in 0..GIF_FRAMES {
            // Ease in and out: a sine from 0 to 1 and back.
            let phase = i as f32 / GIF_FRAMES as f32 * std::f32::consts::TAU;
            let at = 0.5 - 0.5 * phase.cos();
            let at = 0.02 + at * 0.96;
            let frame = split(before, after, at, Some(("Before", name)));
            let rgba = image::DynamicImage::ImageRgb8(frame).to_rgba8();
            // Pause at each end.
            let delay = if i == 0 || i == GIF_FRAMES / 2 { 700 } else { 50 };
            let frame = image::Frame::from_parts(rgba, 0, 0, image::Delay::from_numer_denom_ms(delay, 1));
            encoder.encode_frame(frame).map_err(|e| e.to_string())?;
        }
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_split_shows_each_side_and_the_gif_is_made() {
        let before = RgbImage::from_pixel(100, 60, image::Rgb([0, 0, 200]));
        let after = RgbImage::from_pixel(100, 60, image::Rgb([200, 0, 0]));
        let out = split(&before, &after, 0.5, None);
        assert_eq!(out.get_pixel(10, 10).0, [0, 0, 200]);
        assert_eq!(out.get_pixel(90, 10).0, [200, 0, 0]);
        let gif = animation(&before, &after, "Test").unwrap();
        assert!(gif.starts_with(b"GIF89a"));
    }
}

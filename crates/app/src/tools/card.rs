//! A recipe card: the photo, developed by the camera with the highlighted
//! copy's look, beside a panel with the recipe's name and settings. Made
//! for sharing a recipe in one picture.

use super::{ask_save, photo_or_hint, Owner, Purpose, Renders};
use crate::state::AppState;
use crate::textdraw::{draw, fill, fitted, wrapped};
use eframe::egui;
use image::RgbImage;

/// The long side of the photo on the card, in pixels.
const PHOTO_SIDE: u32 = 1600;

#[derive(Default)]
pub struct Card {
    pub open: bool,
    /// The finished card.
    pub picture: Option<RgbImage>,
    texture: Option<egui::TextureHandle>,
    waiting: bool,
    /// The look the card is being made with: name, settings lines, camera.
    making: Option<(String, Vec<(String, String)>, String, String)>,
    message: Option<String>,
    /// Put the settings under the photo instead of beside it.
    below: bool,
}

impl Card {
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState, renders: &mut Renders) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        super::window(ctx, "Recipe card", 720.0).open(&mut open).show(ctx, |ui| {
            ui.label("The photo developed by the camera with the highlighted copy's look, and the recipe's settings beside it.");
            let Some(raf) = photo_or_hint(ui, state) else { return };
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.below, "Settings under the photo");
                let make = ui.add_enabled(!self.waiting, egui::Button::new(if self.picture.is_some() { "Make again" } else { "Make the card" }));
                if make.clicked() {
                    let job = state.active_job();
                    let name = state.look_name();
                    let lines = job
                        .as_ref()
                        .map(|j| j.settings.summary().into_iter().map(|(l, v)| (l.to_string(), v)).collect())
                        .unwrap_or_default();
                    let model = state.info.as_ref().and_then(|i| i.exif.as_ref()).map(|e| e.model.clone()).unwrap_or_default();
                    let description = state
                        .recipes
                        .active
                        .as_ref()
                        .and_then(|f| state.recipes.library.as_ref().ok().and_then(|l| l.find(f)))
                        .and_then(|e| e.recipe.as_ref().ok().map(|r| r.description.clone()))
                        .unwrap_or_default();
                    self.making = Some((name, lines, model, description));
                    self.waiting = true;
                    self.message = None;
                    renders.ask(state, Owner::Card, 0, &raf, super::for_photo(state, &raf, job), false);
                }
                if self.waiting {
                    ui.spinner();
                    ui.label("The camera is developing…");
                }
                if let Some(picture) = &self.picture {
                    if ui.button("Save…").clicked() {
                        let name = format!("{} card.jpg", self.making.as_ref().map(|m| m.0.clone()).unwrap_or_default());
                        let _ = picture;
                        ask_save(state, Owner::Card, Purpose::SavePicture, "Save the recipe card", &name, ("Pictures", &["jpg", "png"]));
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

    pub fn received(&mut self, ctx: &egui::Context, state: &mut AppState, result: Result<RgbImage, String>) {
        self.waiting = false;
        let photo = match result {
            Ok(photo) => photo,
            Err(e) => {
                self.message = Some(format!("The camera could not develop the photo: {e}"));
                return;
            }
        };
        let (name, lines, model, description) = self.making.clone().unwrap_or_default();
        // The photo as the user turned and cropped it.
        let raf = state.selected.clone();
        let photo = match &raf {
            Some(raf) => {
                let turned = state.orientation_of(raf).apply(image::DynamicImage::ImageRgb8(photo)).to_rgb8();
                match state.crop_of(raf) {
                    Some(crop) => crop.apply(turned),
                    None => turned,
                }
            }
            None => photo,
        };
        let card = compose(&super::shrink(&photo, PHOTO_SIDE), &name, &lines, &model, &description, self.below);
        self.texture = Some(super::texture(ctx, "recipe card", &card));
        self.picture = Some(card);
    }
}

/// Lays out the card.
pub fn compose(photo: &RgbImage, name: &str, lines: &[(String, String)], model: &str, description: &str, below: bool) -> RgbImage {
    const BACKGROUND: [u8; 3] = [24, 24, 26];
    const TEXT: [u8; 3] = [236, 236, 236];
    const WEAK: [u8; 3] = [150, 150, 155];
    let margin = 44u32;
    let (title, body, small) = (58.0, 31.0, 23.0);
    let row = (body * 1.55) as u32;
    let panel_w = if below { photo.width() } else { 680 };
    let text_w = (panel_w - 2 * margin) as f32;
    let about = wrapped(description, small, text_w);
    let about = &about[..about.len().min(4)];
    let columns = if below { 2 } else { 1 };
    let rows = lines.len().div_ceil(columns) as u32;
    let panel_h_needed = margin + (title * 1.5) as u32 + about.len() as u32 * (small * 1.4) as u32 + 16 + rows * row + margin + (small * 2.0) as u32;
    let (width, height) = if below {
        (photo.width() + 2 * margin, photo.height() + 2 * margin + panel_h_needed)
    } else {
        (photo.width() + 2 * margin + panel_w, (photo.height() + 2 * margin).max(panel_h_needed))
    };
    let mut card = RgbImage::from_pixel(width, height, image::Rgb(BACKGROUND));
    image::imageops::replace(&mut card, photo, margin as i64, margin as i64);
    let (px, mut y) = if below { (margin, photo.height() + 2 * margin) } else { (photo.width() + 2 * margin, margin) };
    let x = px as f32;
    draw(&mut card, &fitted(name, title, text_w), x, y as f32, title, TEXT, true);
    y += (title * 1.5) as u32;
    for line in about {
        draw(&mut card, line, x, y as f32, small, WEAK, false);
        y += (small * 1.4) as u32;
    }
    y += 16;
    fill(&mut card, px, y - 8, panel_w - 2 * margin, 1, [70, 70, 75]);
    let column_w = text_w / columns as f32;
    for (i, (label, value)) in lines.iter().enumerate() {
        let (col, r) = if below { ((i as u32) % 2, (i as u32) / 2) } else { (0, i as u32) };
        let cx = x + col as f32 * column_w;
        let cy = (y + r * row) as f32;
        draw(&mut card, &format!("{label}"), cx, cy, body, WEAK, false);
        let label_w = (column_w * 0.52).max(150.0);
        draw(&mut card, &fitted(value, body, column_w - label_w - 12.0), cx + label_w, cy, body, TEXT, false);
    }
    let footer = if model.is_empty() {
        "Developed in-camera with X Recipe Bench".to_string()
    } else {
        format!("Developed in-camera on a Fujifilm {model} with X Recipe Bench")
    };
    draw(&mut card, &fitted(&footer, small, text_w), x, (height - margin - small as u32) as f32, small, WEAK, false);
    card
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_has_the_photo_and_room_for_the_settings() {
        let photo = RgbImage::from_pixel(600, 400, image::Rgb([200, 120, 60]));
        let lines = vec![("Film simulation".to_string(), "Classic Chrome".to_string()), ("Grain".to_string(), "Weak, small".to_string())];
        let beside = compose(&photo, "Kodachrome 64", &lines, "X-T4", "A warm look.", false);
        assert_eq!(beside.width(), 600 + 88 + 680);
        assert_eq!(beside.get_pixel(100, 100).0, [200, 120, 60]);
        let under = compose(&photo, "Kodachrome 64", &lines, "", "", true);
        assert_eq!(under.width(), 688);
        assert!(under.height() > 488);
    }
}

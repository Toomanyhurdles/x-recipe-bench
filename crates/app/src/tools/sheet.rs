//! A contact sheet: the selected photo developed with many recipes, in a
//! labelled grid, as one picture.

use super::{ask_save, photo_or_hint, Owner, Purpose, RecipeChoice, Renders};
use crate::camera_worker::RecipeJob;
use crate::state::AppState;
use crate::textdraw::{draw, fitted};
use eframe::egui;
use image::RgbImage;

/// The most recipes on one sheet.
pub const MOST: usize = 30;
/// Width of one picture on the sheet.
const CELL: u32 = 520;

#[derive(Default)]
pub struct Sheet {
    pub open: bool,
    choice: RecipeChoice,
    /// Include the original look as the first picture.
    original: bool,
    jobs: Vec<Option<RecipeJob>>,
    results: Vec<Option<Result<RgbImage, String>>>,
    pub picture: Option<RgbImage>,
    texture: Option<egui::TextureHandle>,
    title: String,
}

impl Sheet {
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState, renders: &mut Renders) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        super::window(ctx, "Contact sheet", 760.0).open(&mut open).show(ctx, |ui| {
            ui.label("The selected photo developed with several recipes, side by side in one picture.");
            let Some(raf) = photo_or_hint(ui, state) else { return };
            let jobs = ui.horizontal(|ui| {
                ui.label("Recipes");
                super::recipe_choice(ui, "sheet_recipes", state, &mut self.choice)
            }).inner;
            ui.checkbox(&mut self.original, "Start with the original look");
            let busy = renders.waiting(Owner::Sheet) > 0;
            ui.horizontal(|ui| {
                let count = jobs.len().min(MOST);
                let ok = count > 0 && !busy;
                let make = ui.add_enabled(ok, egui::Button::new(format!("Make the sheet ({count} recipes)")));
                let make = if jobs.len() > MOST { make.on_hover_text(format!("Only the first {MOST} are used.")) } else { make };
                if make.on_disabled_hover_text("Tick recipes in the Recipe Manager, or choose a category.").clicked() {
                    self.jobs = self.original.then_some(None).into_iter().chain(jobs.into_iter().take(MOST).map(Some)).collect();
                    self.results = vec![None; self.jobs.len()];
                    self.title = raf.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    self.picture = None;
                    self.texture = None;
                    renders.forget(Owner::Sheet);
                    for (index, job) in self.jobs.iter().enumerate() {
                        renders.ask(state, Owner::Sheet, index, &raf, super::for_photo(state, &raf, job.clone()), false);
                    }
                }
                if busy {
                    let done = self.results.iter().filter(|r| r.is_some()).count();
                    ui.spinner();
                    ui.label(format!("{done} of {} developed…", self.results.len()));
                    if ui.button("Stop").clicked() {
                        renders.forget(Owner::Sheet);
                        self.finish(ctx, state);
                    }
                }
                if self.picture.is_some() && ui.button("Save…").clicked() {
                    let name = format!("{} contact sheet.jpg", self.title.trim_end_matches(".RAF"));
                    ask_save(state, Owner::Sheet, Purpose::SavePicture, "Save the contact sheet", &name, ("Pictures", &["jpg", "png"]));
                }
            });
            if let Some(texture) = &self.texture {
                super::show_texture(ui, texture, egui::vec2(ui.available_width(), 560.0));
            }
        });
        self.open = open;
    }

    pub fn received(&mut self, ctx: &egui::Context, state: &mut AppState, index: usize, result: Result<RgbImage, String>) {
        if let Some(slot) = self.results.get_mut(index) {
            *slot = Some(result.map(|p| super::shrink(&p, CELL)));
        }
        if self.results.iter().all(|r| r.is_some()) {
            self.finish(ctx, state);
        }
    }

    fn finish(&mut self, ctx: &egui::Context, state: &mut AppState) {
        let mut cells: Vec<(String, RgbImage)> = Vec::new();
        for (job, result) in self.jobs.iter().zip(&self.results) {
            let name = job.as_ref().map(|j| j.name.clone()).unwrap_or_else(|| crate::state::ORIGINAL.into());
            match result {
                Some(Ok(picture)) => cells.push((name, picture.clone())),
                Some(Err(e)) => state.log(format!("Contact sheet: could not develop with {name}: {e}")),
                None => {}
            }
        }
        if cells.is_empty() {
            return;
        }
        let sheet = compose(&self.title, &cells);
        self.texture = Some(super::texture(ctx, "contact sheet", &sheet));
        self.picture = Some(sheet);
    }
}

/// Lays the pictures out in a grid, each with its name underneath.
pub fn compose(title: &str, cells: &[(String, RgbImage)]) -> RgbImage {
    let columns = (cells.len() as f32).sqrt().ceil().max(1.0) as u32;
    let columns = columns.min(6);
    let rows = (cells.len() as u32).div_ceil(columns);
    let cell_h = cells.iter().map(|(_, p)| p.height() * CELL / p.width().max(1)).max().unwrap_or(CELL);
    let (gap, label, header) = (16u32, 40u32, 70u32);
    let width = columns * CELL + (columns + 1) * gap;
    let height = header + rows * (cell_h + label + gap) + gap;
    let mut sheet = RgbImage::from_pixel(width, height, image::Rgb([245, 245, 243]));
    draw(&mut sheet, &fitted(title, 34.0, width as f32 - 40.0), gap as f32 + 4.0, 18.0, 34.0, [30, 30, 30], true);
    for (i, (name, picture)) in cells.iter().enumerate() {
        let (c, r) = (i as u32 % columns, i as u32 / columns);
        let x = gap + c * (CELL + gap);
        let y = header + r * (cell_h + label + gap);
        let scaled = if picture.width() != CELL {
            crate::resize::resize(picture, CELL, (picture.height() * CELL / picture.width().max(1)).max(1), crate::resize::Quality::Best)
        } else {
            picture.clone()
        };
        let offset = (cell_h - scaled.height()) / 2;
        image::imageops::replace(&mut sheet, &scaled, x as i64, (y + offset) as i64);
        draw(&mut sheet, &fitted(name, 24.0, CELL as f32), x as f32, (y + cell_h + 6) as f32, 24.0, [40, 40, 40], false);
    }
    sheet
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_go_into_a_grid() {
        let cells: Vec<(String, RgbImage)> =
            (0..5).map(|i| (format!("Recipe {i}"), RgbImage::from_pixel(CELL, 346, image::Rgb([i * 40, 0, 0])))).collect();
        let sheet = compose("DSCF0001.RAF", &cells);
        // Five pictures: three columns, two rows.
        assert_eq!(sheet.width(), 3 * CELL + 4 * 16);
        assert_eq!(sheet.get_pixel(16 + CELL + 16 + 10, 70 + 10).0, [40, 0, 0]);
    }
}

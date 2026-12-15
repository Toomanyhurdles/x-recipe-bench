//! A recipe as a 3D LUT (.cube) for Lightroom, Resolve, video editors and
//! other programs.
//!
//! The camera develops a few photos twice: once in a plain standard look
//! (PROVIA/Standard with every setting neutral) and once with the recipe.
//! Each pair of matching pixels says where a colour of the standard look
//! goes in the recipe's look; those are gathered into a 33×33×33 table.
//! Colours no photo showed are filled in from their neighbours. The LUT is
//! for pictures that start out in the standard look (for example a camera
//! JPEG shot in PROVIA, or a raw file developed with a PROVIA profile).
//! It carries colour and tone, not grain, sharpening or clarity.

use super::{ask_save, photo_or_hint, Owner, Purpose, Renders};
use crate::camera_worker::RecipeJob;
use crate::state::AppState;
use eframe::egui;
use image::RgbImage;
use std::path::{Path, PathBuf};
use xrp_recipes::settings::{Grain, Level};
use xrp_recipes::Settings;

pub const SIZE: usize = 33;

/// The plain look the LUT starts from.
pub fn standard_look() -> Settings {
    Settings {
        film_simulation: Some(0x01),
        grain: Some(Grain { strength: Level::Off, large: false }),
        color_chrome: Some(Level::Off),
        color_chrome_blue: Some(Level::Off),
        smooth_skin: Some(Level::Off),
        dynamic_range: Some(100),
        highlight: Some(0),
        shadow: Some(0),
        color: Some(0),
        sharpness: Some(0),
        clarity: Some(0),
        noise_reduction: Some(0),
        ..Default::default()
    }
}

/// The table being gathered: for each cell, the sum of the colours it
/// maps to and how many pixels fell in it.
pub struct Table {
    sums: Vec<[f64; 3]>,
    counts: Vec<u32>,
}

impl Default for Table {
    fn default() -> Self {
        Table { sums: vec![[0.0; 3]; SIZE * SIZE * SIZE], counts: vec![0; SIZE * SIZE * SIZE] }
    }
}

fn cell(r: usize, g: usize, b: usize) -> usize {
    r + SIZE * (g + SIZE * b)
}

impl Table {
    /// Adds the pixels of one photo in the standard look and with the recipe.
    pub fn add(&mut self, standard: &RgbImage, recipe: &RgbImage) {
        let (w, h) = (standard.width().min(recipe.width()), standard.height().min(recipe.height()));
        let at = |v: u8| ((v as f32 / 255.0) * (SIZE - 1) as f32).round() as usize;
        for y in 0..h {
            for x in 0..w {
                let (s, r) = (standard.get_pixel(x, y), recipe.get_pixel(x, y));
                let i = cell(at(s[0]), at(s[1]), at(s[2]));
                for c in 0..3 {
                    self.sums[i][c] += r[c] as f64 / 255.0;
                }
                self.counts[i] += 1;
            }
        }
    }

    /// How many cells some photo filled.
    pub fn filled(&self) -> usize {
        self.counts.iter().filter(|c| **c > 0).count()
    }

    /// The finished table: each cell's colour, with the empty ones filled
    /// by spreading the change (recipe minus standard) from filled
    /// neighbours, and any left over unchanged.
    pub fn finish(&self) -> Vec<[f32; 3]> {
        let identity = |i: usize| {
            let (r, g, b) = (i % SIZE, (i / SIZE) % SIZE, i / (SIZE * SIZE));
            [r as f32 / (SIZE - 1) as f32, g as f32 / (SIZE - 1) as f32, b as f32 / (SIZE - 1) as f32]
        };
        let n = SIZE * SIZE * SIZE;
        // The change at each filled cell.
        let mut change: Vec<Option<[f32; 3]>> = (0..n)
            .map(|i| {
                (self.counts[i] > 0).then(|| {
                    let id = identity(i);
                    let mean = self.sums[i].map(|s| (s / self.counts[i] as f64) as f32);
                    [mean[0] - id[0], mean[1] - id[1], mean[2] - id[2]]
                })
            })
            .collect();
        // Grow outwards: each round fills cells next to filled ones.
        for _ in 0..SIZE * 2 {
            let mut added = false;
            let previous = change.clone();
            for i in 0..n {
                if previous[i].is_some() {
                    continue;
                }
                let (r, g, b) = (i % SIZE, (i / SIZE) % SIZE, i / (SIZE * SIZE));
                let mut sum = [0.0f32; 3];
                let mut count = 0;
                for (dr, dg, db) in [(1i32, 0i32, 0i32), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
                    let (nr, ng, nb) = (r as i32 + dr, g as i32 + dg, b as i32 + db);
                    if [nr, ng, nb].iter().any(|v| *v < 0 || *v >= SIZE as i32) {
                        continue;
                    }
                    if let Some(c) = previous[cell(nr as usize, ng as usize, nb as usize)] {
                        for k in 0..3 {
                            sum[k] += c[k];
                        }
                        count += 1;
                    }
                }
                if count > 0 {
                    change[i] = Some(sum.map(|s| s / count as f32));
                    added = true;
                }
            }
            if !added {
                break;
            }
        }
        (0..n)
            .map(|i| {
                let id = identity(i);
                let c = change[i].unwrap_or([0.0; 3]);
                [(id[0] + c[0]).clamp(0.0, 1.0), (id[1] + c[1]).clamp(0.0, 1.0), (id[2] + c[2]).clamp(0.0, 1.0)]
            })
            .collect()
    }
}

/// The table as a .cube file (red changing fastest, as the format asks).
pub fn cube_text(title: &str, table: &[[f32; 3]]) -> String {
    let mut out = format!(
        "# Made by X Recipe Bench from renders by the camera.\n# Apply to pictures in the standard PROVIA look.\nTITLE \"{}\"\nLUT_3D_SIZE {SIZE}\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1\n",
        title.replace('"', "'")
    );
    for c in table {
        out.push_str(&format!("{:.6} {:.6} {:.6}\n", c[0], c[1], c[2]));
    }
    out
}

pub struct Lut {
    pub open: bool,
    photos: usize,
    job: Option<RecipeJob>,
    /// Photos being developed: each with its standard and recipe pictures.
    queue: Vec<(PathBuf, Option<RgbImage>, Option<RgbImage>)>,
    table: Table,
    finished: Option<Vec<[f32; 3]>>,
    message: Option<String>,
}

impl Default for Lut {
    fn default() -> Self {
        Lut { open: false, photos: 4, job: None, queue: Vec::new(), table: Table::default(), finished: None, message: None }
    }
}

impl Lut {
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState, renders: &mut Renders) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        super::window(ctx, "Export recipe as LUT", 560.0).open(&mut open).show(ctx, |ui| {
            ui.label(
                "Turns the highlighted copy's look into a 3D LUT (.cube). The camera develops a few photos in the plain \
                 PROVIA/Standard look and with the recipe, and the LUT learns the difference. Use it on pictures that \
                 start in the PROVIA look. It carries colour and tone; grain, sharpening and clarity are not in a LUT.",
            );
            let Some(raf) = photo_or_hint(ui, state) else { return };
            let busy = renders.waiting(Owner::Lut) > 0;
            ui.horizontal(|ui| {
                ui.label("Photos to learn from");
                ui.add_enabled(!busy, egui::Slider::new(&mut self.photos, 1..=8));
            })
            .response
            .on_hover_text("The selected photo and the ones after it in the Photos list. Varied photos give a fuller LUT.");
            ui.horizontal(|ui| {
                let job = state.active_job().filter(|j| !j.settings.is_empty());
                let start = ui.add_enabled(job.is_some() && !busy, egui::Button::new(format!("Make the LUT of \"{}\"", state.look_name())));
                if start.on_disabled_hover_text("Choose a recipe for the highlighted copy first.").clicked() {
                    let files = state.visible_files();
                    let from = files.iter().position(|f| f == &raf).unwrap_or(0);
                    let photos: Vec<PathBuf> = files.iter().cycle().skip(from).take(self.photos.min(files.len())).cloned().collect();
                    self.job = job;
                    self.table = Table::default();
                    self.finished = None;
                    self.message = None;
                    self.queue = photos.iter().map(|p| (p.clone(), None, None)).collect();
                    renders.forget(Owner::Lut);
                    let standard = RecipeJob { file_name: "standard".into(), name: "PROVIA/Standard".into(), settings: standard_look() };
                    for (i, photo) in photos.iter().enumerate() {
                        renders.ask(state, Owner::Lut, 2 * i, photo, Some(standard.clone()), false);
                        renders.ask(state, Owner::Lut, 2 * i + 1, photo, self.job.clone(), false);
                    }
                }
                if busy {
                    ui.spinner();
                    let done = self.queue.iter().filter(|q| q.1.is_some() || q.2.is_some()).count();
                    ui.label(format!("Developing… ({done} of {} photos started)", self.queue.len()));
                }
                if self.finished.is_some() && ui.button("Save .cube…").clicked() {
                    let name = format!("{}.cube", self.job.as_ref().map(|j| j.name.clone()).unwrap_or_else(|| "recipe".into()));
                    ask_save(state, Owner::Lut, Purpose::SaveLut, "Save the LUT", &name, ("Cube LUT", &["cube"]));
                }
            });
            if let Some(m) = &self.message {
                ui.label(m);
            }
        });
        self.open = open;
    }

    pub fn received(&mut self, state: &mut AppState, renders: &mut Renders, index: usize, result: Result<RgbImage, String>) {
        let Some(entry) = self.queue.get_mut(index / 2) else { return };
        match result {
            Ok(picture) => {
                if index % 2 == 0 {
                    entry.1 = Some(picture);
                } else {
                    entry.2 = Some(picture);
                }
            }
            Err(e) => state.log(format!("LUT: could not develop {}: {e}", entry.0.display())),
        }
        if entry.1.is_some() && entry.2.is_some() {
            if let (Some(standard), Some(recipe)) = (entry.1.take(), entry.2.take()) {
                self.table.add(&standard, &recipe);
            }
        }
        if renders.waiting(Owner::Lut) == 0 {
            let filled = self.table.filled();
            self.finished = Some(self.table.finish());
            self.message = Some(format!(
                "Done: the photos covered {} of {} colours ({:.0}%); the rest were filled in from their neighbours.",
                filled,
                SIZE * SIZE * SIZE,
                filled as f32 * 100.0 / (SIZE * SIZE * SIZE) as f32
            ));
        }
    }

    pub fn save(&mut self, state: &mut AppState, path: &Path) {
        let Some(table) = &self.finished else { return };
        let title = self.job.as_ref().map(|j| j.name.clone()).unwrap_or_default();
        let line = match craft_atomic::atomic_write(path, cube_text(&title, table).as_bytes()) {
            Ok(()) => format!("Saved the LUT to {}.", path.display()),
            Err(e) => format!("Could not save the LUT: {e}"),
        };
        state.log(line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_change_is_learnt_and_spread() {
        // The "recipe" makes everything redder by 30.
        let standard = RgbImage::from_fn(64, 64, |x, y| image::Rgb([(x * 3) as u8, (y * 3) as u8, 100]));
        let recipe = RgbImage::from_fn(64, 64, |x, y| image::Rgb([((x * 3) as u8).saturating_add(30), (y * 3) as u8, 100]));
        let mut table = Table::default();
        table.add(&standard, &recipe);
        assert!(table.filled() > 10);
        let lut = table.finish();
        // A cell no pixel fell in (pure blue) has picked up the red shift too.
        let blue = lut[cell(0, 0, SIZE - 1)];
        assert!(blue[0] > 0.05, "{blue:?}");
        let text = cube_text("Test \"x\"", &lut);
        assert!(text.contains("LUT_3D_SIZE 33") && text.contains("TITLE \"Test 'x'\""));
        assert_eq!(text.lines().filter(|l| l.starts_with(|c: char| c.is_ascii_digit())).count(), SIZE * SIZE * SIZE);
    }
}

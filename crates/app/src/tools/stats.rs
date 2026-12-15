//! Usage statistics: what the photos in a folder were shot with — film
//! simulations, recipes from the library (matched by their look), cameras,
//! lenses, focal lengths and ISO. Read from the photos' own details, in the
//! background; no camera needed.

use crate::state::AppState;
use eframe::egui;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use xrp_recipes::Settings;

/// Counts, by name.
pub type Counts = BTreeMap<String, usize>;

#[derive(Default, Clone)]
pub struct Report {
    pub photos: usize,
    pub films: Counts,
    pub recipes: Counts,
    pub cameras: Counts,
    pub lenses: Counts,
    pub focal: Counts,
    pub iso: Counts,
}

#[derive(Default)]
pub struct Stats {
    pub open: bool,
    subfolders: bool,
    report: Option<Report>,
    working: Option<Receiver<Report>>,
}

/// Every photo file in a folder (RAF and JPEG), optionally in its subfolders too.
fn photos_in(folder: &Path, deep: bool, out: &mut Vec<PathBuf>, depth: usize) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if deep && depth < 8 {
                photos_in(&path, deep, out, depth + 1);
            }
        } else if path.extension().is_some_and(|e| ["raf", "jpg", "jpeg"].iter().any(|x| e.eq_ignore_ascii_case(x))) {
            out.push(path);
        }
    }
}

/// True if the photo's look matches the recipe on every setting the recipe sets.
pub fn look_matches(look: &Settings, recipe: &Settings) -> bool {
    let set = |r: &Option<i32>, l: &Option<i32>| r.is_none() || r == l;
    recipe.film_simulation.is_some()
        && recipe.film_simulation == look.film_simulation
        && set(&recipe.highlight, &look.highlight)
        && set(&recipe.shadow, &look.shadow)
        && set(&recipe.color, &look.color)
        && set(&recipe.sharpness, &look.sharpness)
        && set(&recipe.dynamic_range, &look.dynamic_range)
        && set(&recipe.wb_shift_red, &look.wb_shift_red)
        && set(&recipe.wb_shift_blue, &look.wb_shift_blue)
        && (recipe.grain.is_none() || recipe.grain == look.grain)
        && (recipe.color_chrome.is_none() || recipe.color_chrome == look.color_chrome)
}

/// Gathers the counts (run in the background).
pub fn gather(files: &[PathBuf], recipes: &[(String, Settings)]) -> Report {
    let mut report = Report::default();
    let bump = |map: &mut Counts, key: String| {
        if !key.is_empty() {
            *map.entry(key).or_default() += 1;
        }
    };
    // A RAW+JPEG pair is one photo.
    let mut seen = std::collections::HashSet::new();
    for file in files {
        let stem = file.with_extension("");
        if !seen.insert(stem) {
            continue;
        }
        let Ok(Some(exif)) = xrp_camera::exif::read_file(file) else { continue };
        report.photos += 1;
        bump(&mut report.cameras, exif.model.clone());
        bump(&mut report.lenses, exif.lens.clone());
        if let Some(f) = exif.focal_length {
            bump(&mut report.focal, format!("{} mm", f.round()));
        }
        if let Some(iso) = exif.iso {
            let bucket = match iso {
                0..=200 => "up to ISO 200",
                201..=800 => "ISO 250–800",
                801..=3200 => "ISO 1000–3200",
                _ => "above ISO 3200",
            };
            bump(&mut report.iso, bucket.into());
        }
        if let Some(look) = xrp_recipes::from_photo::look(&exif) {
            if let Some(film) = look.film_simulation.and_then(xrp_recipes::settings::film_simulation_name) {
                bump(&mut report.films, film.to_string());
            }
            let matched = recipes.iter().find(|(_, r)| look_matches(&look, r)).map(|(n, _)| n.clone());
            bump(&mut report.recipes, matched.unwrap_or_else(|| "(no recipe in the library)".into()));
        }
    }
    report
}

impl Stats {
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState) {
        if !self.open {
            return;
        }
        if let Some(rx) = &self.working {
            if let Ok(report) = rx.try_recv() {
                self.report = Some(report);
                self.working = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        let mut open = self.open;
        super::window(ctx, "Usage statistics", 620.0).open(&mut open).default_height(560.0).show(ctx, |ui| {
            ui.label("What the photos in the open folder were shot with, read from the photos themselves.");
            let Some(folder) = state.folder.clone() else {
                ui.label(egui::RichText::new("Open a folder of photos first.").weak());
                return;
            };
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.subfolders, "Include subfolders");
                if ui.add_enabled(self.working.is_none(), egui::Button::new("Count")).clicked() {
                    let mut files = Vec::new();
                    photos_in(&folder, self.subfolders, &mut files, 0);
                    let recipes: Vec<(String, Settings)> = state
                        .recipes
                        .library
                        .as_ref()
                        .map(|l| l.recipes.iter().filter(|e| e.recipe.is_ok()).map(|e| (e.display_name(), e.settings.clone())).collect())
                        .unwrap_or_default();
                    let (tx, rx) = std::sync::mpsc::channel();
                    let ctx = ctx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(gather(&files, &recipes));
                        ctx.request_repaint();
                    });
                    self.working = Some(rx);
                }
                if self.working.is_some() {
                    ui.spinner();
                    ui.label("Reading the photos…");
                }
            });
            let Some(report) = &self.report else { return };
            ui.label(format!("{} photos", report.photos));
            egui::ScrollArea::vertical().id_salt("stats_scroll").show(ui, |ui| {
                for (title, counts) in [
                    ("Film simulations", &report.films),
                    ("Recipes", &report.recipes),
                    ("Cameras", &report.cameras),
                    ("Lenses", &report.lenses),
                    ("Focal lengths", &report.focal),
                    ("ISO", &report.iso),
                ] {
                    if counts.is_empty() {
                        continue;
                    }
                    ui.add_space(6.0);
                    ui.strong(title);
                    bars(ui, counts);
                }
            });
        });
        self.open = open;
    }
}

/// Horizontal bars, most first (at most twelve).
fn bars(ui: &mut egui::Ui, counts: &Counts) {
    let mut rows: Vec<(&String, &usize)> = counts.iter().collect();
    rows.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let most = rows.first().map(|r| *r.1).unwrap_or(1).max(1);
    let total: usize = rows.iter().map(|r| *r.1).sum();
    let width = (ui.available_width() - 260.0).max(80.0);
    for (name, count) in rows.into_iter().take(12) {
        ui.horizontal(|ui| {
            ui.add_sized([200.0, 18.0], egui::Label::new(name.as_str()).truncate());
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 14.0), egui::Sense::hover());
            let fill = egui::Rect::from_min_size(rect.min, egui::vec2(width * *count as f32 / most as f32, rect.height()));
            ui.painter().rect_filled(fill, 2.0, ui.visuals().selection.bg_fill);
            ui.label(format!("{count} ({:.0}%)", *count as f32 * 100.0 / total.max(1) as f32));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_matches_a_recipe_on_what_the_recipe_sets() {
        let recipe = Settings { film_simulation: Some(0x0B), highlight: Some(-10), ..Default::default() };
        let look = Settings { film_simulation: Some(0x0B), highlight: Some(-10), shadow: Some(20), ..Default::default() };
        assert!(look_matches(&look, &recipe));
        let other = Settings { highlight: Some(0), ..look.clone() };
        assert!(!look_matches(&other, &recipe));
        assert!(!look_matches(&look, &Settings::default()), "a recipe without a film simulation matches nothing");
    }
}

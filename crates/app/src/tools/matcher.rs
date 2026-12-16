//! Recipe from an edit: given a picture edited elsewhere (darktable,
//! Lightroom…) from the selected RAF, search with the camera's own renders
//! for the recipe that comes closest to it.
//!
//! The search is this project's own. Both pictures are compared small, in
//! CIE Lab, as the mean colour difference (ΔE) of matching pixels. First
//! every film simulation is tried; then each setting in turn is stepped
//! around its best value, keeping any step that comes closer, for a few
//! rounds or until the renders allowed are used up. Sharpness, noise
//! reduction and grain cannot be seen small; when asked, a last round
//! compares the fine detail of larger renders to settle them.
//! The exposure found is kept as the photo's own exposure, not in the recipe.

use crate::panels::TextMenu;
use super::{photo_or_hint, Owner, Purpose, Renders};
use crate::camera_worker::RecipeJob;
use crate::state::AppState;
use eframe::egui;
use image::RgbImage;
use std::path::{Path, PathBuf};
use xrp_recipes::settings::{Grain, Level, WhiteBalance, FILM_SIMULATIONS};
use xrp_recipes::Settings;

/// The long side the pictures are compared at.
const SMALL: u32 = 96;
/// The long side fine detail is compared at.
const DETAIL: u32 = 720;
pub const DEFAULT_BUDGET: usize = 200;

/// A picture as Lab colours, small.
#[derive(Clone)]
struct Lab {
    width: u32,
    height: u32,
    pixels: Vec<[f32; 3]>,
}

fn to_lab(rgb: [u8; 3]) -> [f32; 3] {
    let linear = |c: u8| {
        let c = c as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let (r, g, b) = (linear(rgb[0]), linear(rgb[1]), linear(rgb[2]));
    let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
    let f = |t: f32| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// The centre of a picture cut to `aspect` (width ÷ height).
fn cut_to(picture: &RgbImage, aspect: f32) -> RgbImage {
    let (w, h) = (picture.width() as f32, picture.height() as f32);
    let (cw, ch) = if w / h > aspect { (h * aspect, h) } else { (w, w / aspect) };
    let (x, y) = (((w - cw) / 2.0) as u32, ((h - ch) / 2.0) as u32);
    image::imageops::crop_imm(picture, x, y, (cw as u32).max(1), (ch as u32).max(1)).to_image()
}

fn lab_of(picture: &RgbImage, aspect: f32) -> Lab {
    let cut = cut_to(picture, aspect);
    let small = image::imageops::resize(&cut, SMALL, ((SMALL as f32 / aspect).round() as u32).max(1), image::imageops::FilterType::Triangle);
    Lab { width: small.width(), height: small.height(), pixels: small.pixels().map(|p| to_lab(p.0)).collect() }
}

/// Mean colour difference (ΔE 1976) between two small pictures.
fn difference(a: &Lab, b: &Lab) -> f32 {
    if a.width != b.width || a.height != b.height || a.pixels.is_empty() {
        return f32::MAX;
    }
    a.pixels.iter().zip(&b.pixels).map(|(p, q)| ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()).sum::<f32>()
        / a.pixels.len() as f32
}

/// How much fine detail and noise a picture has: the mean size of the
/// difference between each pixel's brightness and its neighbours'.
fn detail(picture: &RgbImage, aspect: f32) -> f32 {
    let cut = cut_to(picture, aspect);
    let side = DETAIL.min(cut.width());
    let gray = image::imageops::grayscale(&image::imageops::resize(&cut, side, ((side as f32 / aspect) as u32).max(3), image::imageops::FilterType::Triangle));
    let (w, h) = (gray.width(), gray.height());
    let mut total = 0.0f64;
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let c = gray.get_pixel(x, y)[0] as f64 * 4.0;
            let around = gray.get_pixel(x - 1, y)[0] as f64 + gray.get_pixel(x + 1, y)[0] as f64 + gray.get_pixel(x, y - 1)[0] as f64 + gray.get_pixel(x, y + 1)[0] as f64;
            total += (c - around).abs();
        }
    }
    (total / ((w - 2) * (h - 2)).max(1) as f64) as f32
}

/// The settings the search steps through, after the film simulation.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Knob {
    Exposure,
    ShiftRed,
    ShiftBlue,
    Highlight,
    Shadow,
    Color,
    DynamicRange,
    ColorChrome,
    ColorChromeBlue,
    // The detail round.
    Sharpness,
    NoiseReduction,
    Grain,
}

const LOOK_KNOBS: [Knob; 9] = [
    Knob::Exposure,
    Knob::ShiftRed,
    Knob::ShiftBlue,
    Knob::Highlight,
    Knob::Shadow,
    Knob::Color,
    Knob::DynamicRange,
    Knob::ColorChrome,
    Knob::ColorChromeBlue,
];
const DETAIL_KNOBS: [Knob; 3] = [Knob::Sharpness, Knob::NoiseReduction, Knob::Grain];

/// Values to try for a knob around the current settings.
fn tries(knob: Knob, s: &Settings, half_tones: bool) -> Vec<Settings> {
    let mut out = Vec::new();
    let mut numeric = |current: i32, lo: i32, hi: i32, steps: &[i32], set: &dyn Fn(&mut Settings, i32)| {
        let mut values: Vec<i32> = steps.iter().flat_map(|d| [current + d, current - d]).filter(|v| (lo..=hi).contains(v) && *v != current).collect();
        values.sort();
        values.dedup();
        for v in values {
            let mut t = s.clone();
            set(&mut t, v);
            out.push(t);
        }
    };
    let tone_step = if half_tones { 5 } else { 10 };
    match knob {
        Knob::Exposure => numeric(s.exposure_thirds.unwrap_or(0), -9, 9, &[1, 3, 6], &|t, v| t.exposure_thirds = Some(v)),
        Knob::ShiftRed => numeric(s.wb_shift_red.unwrap_or(0), -9, 9, &[1, 3, 6], &|t, v| {
            t.wb_shift_red = Some(v);
            t.white_balance.get_or_insert(WhiteBalance::AsShot);
        }),
        Knob::ShiftBlue => numeric(s.wb_shift_blue.unwrap_or(0), -9, 9, &[1, 3, 6], &|t, v| {
            t.wb_shift_blue = Some(v);
            t.white_balance.get_or_insert(WhiteBalance::AsShot);
        }),
        Knob::Highlight => numeric(s.highlight.unwrap_or(0), -20, 40, &[tone_step, 2 * tone_step, 20], &|t, v| t.highlight = Some(v)),
        Knob::Shadow => numeric(s.shadow.unwrap_or(0), -20, 40, &[tone_step, 2 * tone_step, 20], &|t, v| t.shadow = Some(v)),
        Knob::Color => numeric(s.color.unwrap_or(0), -40, 40, &[10, 20, 40], &|t, v| t.color = Some(v)),
        Knob::Sharpness => numeric(s.sharpness.unwrap_or(0), -40, 40, &[20, 40], &|t, v| t.sharpness = Some(v)),
        Knob::NoiseReduction => numeric(s.noise_reduction.unwrap_or(0), -4, 4, &[2, 4], &|t, v| t.noise_reduction = Some(v)),
        Knob::DynamicRange => {
            for d in [100, 200, 400] {
                if s.dynamic_range != Some(d) {
                    let mut t = s.clone();
                    t.dynamic_range = Some(d);
                    out.push(t);
                }
            }
        }
        Knob::ColorChrome | Knob::ColorChromeBlue => {
            for l in [Level::Off, Level::Weak, Level::Strong] {
                let current = if knob == Knob::ColorChrome { s.color_chrome } else { s.color_chrome_blue };
                if current.unwrap_or(Level::Off) != l {
                    let mut t = s.clone();
                    if knob == Knob::ColorChrome {
                        t.color_chrome = Some(l);
                    } else {
                        t.color_chrome_blue = Some(l);
                    }
                    out.push(t);
                }
            }
        }
        Knob::Grain => {
            for (strength, large) in [(Level::Off, false), (Level::Weak, false), (Level::Strong, false), (Level::Weak, true), (Level::Strong, true)] {
                let g = Grain { strength, large };
                if s.grain != Some(g) {
                    let mut t = s.clone();
                    t.grain = Some(g);
                    out.push(t);
                }
            }
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Stage {
    Idle,
    Start,
    Films,
    Look { pass: usize, knob: usize, improved: bool },
    Detail { knob: usize },
    Done,
}

impl Default for Stage {
    fn default() -> Self {
        Stage::Idle
    }
}

pub struct Matcher {
    pub open: bool,
    target_path: Option<PathBuf>,
    target: Option<RgbImage>,
    target_texture: Option<egui::TextureHandle>,
    pub budget: usize,
    pub match_detail: bool,
    stage: Stage,
    raf: Option<PathBuf>,
    aspect: f32,
    target_lab: Option<Lab>,
    target_detail: f32,
    /// The renders asked for in this step, and their scores as they come.
    batch: Vec<Settings>,
    scores: Vec<Option<(f32, Option<RgbImage>)>>,
    pub used: usize,
    best: Option<(Settings, f32)>,
    best_picture: Option<RgbImage>,
    best_texture: Option<egui::TextureHandle>,
    /// The colour difference of the best before the detail round.
    look_score: f32,
    half_tones: bool,
    newest_film: Option<i32>,
    seconds_per_render: f32,
    batch_started: Option<std::time::Instant>,
    message: Option<String>,
    name: String,
    keep_exposure: bool,
}

impl Default for Matcher {
    fn default() -> Self {
        Matcher {
            open: false,
            target_path: None,
            target: None,
            target_texture: None,
            budget: DEFAULT_BUDGET,
            match_detail: false,
            stage: Stage::Idle,
            raf: None,
            aspect: 1.5,
            target_lab: None,
            target_detail: 0.0,
            batch: Vec::new(),
            scores: Vec::new(),
            used: 0,
            best: None,
            best_picture: None,
            best_texture: None,
            look_score: f32::MAX,
            half_tones: true,
            newest_film: None,
            seconds_per_render: 1.6,
            batch_started: None,
            message: None,
            name: "Matched look".into(),
            keep_exposure: true,
        }
    }
}

impl Matcher {
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState, renders: &mut Renders) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        super::window(ctx, "Recipe from an edit", 860.0).open(&mut open).show(ctx, |ui| {
            ui.label(
                "Choose a picture you edited elsewhere from the selected RAF. The camera then develops the RAF many times, \
                 looking for the recipe that comes closest to your edit. The edit should show the whole frame, the same way up.",
            );
            let Some(raf) = photo_or_hint(ui, state) else { return };
            let running = !matches!(self.stage, Stage::Idle | Stage::Done);
            ui.horizontal(|ui| {
                if ui.add_enabled(!running, egui::Button::new("Choose the edited picture…")).clicked() {
                    if let Some(path) = std::env::var_os("XRB_TEST_EDITED") {
                        self.target_picked(ctx, state, Path::new(&path));
                    } else {
                        let dialog = craft_dialogs::FileDialog::open()
                            .title("The edited picture")
                            .filter("Pictures", &["jpg", "jpeg", "JPG", "png", "tif", "tiff"]);
                        state.dialogs.ask(dialog, crate::state::Asked::Tool { owner: Owner::Matcher, purpose: Purpose::OpenEdited });
                    }
                }
                if let Some(path) = &self.target_path {
                    ui.label(path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                }
            });
            ui.horizontal(|ui| {
                ui.label("Renders to spend");
                ui.add_enabled(!running, egui::Slider::new(&mut self.budget, 40..=600).step_by(10.0));
                let minutes = (self.budget as f32 * self.seconds_per_render / 60.0).ceil();
                ui.label(egui::RichText::new(format!("about {minutes:.0} min")).weak());
                ui.add_enabled(!running, egui::Checkbox::new(&mut self.match_detail, "Match the texture as well"))
                    .on_hover_text("A last round on larger renders settles sharpness, noise reduction and grain. It takes longer.");
            });
            ui.horizontal(|ui| {
                let can_start = self.target.is_some() && !running;
                if ui.add_enabled(can_start, egui::Button::new("Search")).clicked() {
                    self.start(state, renders, &raf);
                }
                if running {
                    if ui.button("Stop").clicked() {
                        renders.forget(Owner::Matcher);
                        self.stage = Stage::Done;
                    }
                    ui.spinner();
                    let left = self.budget.saturating_sub(self.used);
                    let minutes = (left as f32 * self.seconds_per_render / 60.0).ceil();
                    ui.label(format!("{} of {} renders, {}; up to {minutes:.0} min left", self.used, self.budget, self.stage_name()));
                }
            });
            if let Some(message) = &self.message {
                ui.colored_label(ui.visuals().warn_fg_color, message);
            }
            ui.horizontal(|ui| {
                let half = (ui.available_width() - 16.0) / 2.0;
                ui.vertical(|ui| {
                    ui.label("Your edit");
                    if let Some(t) = &self.target_texture {
                        super::show_texture(ui, t, egui::vec2(half, 300.0));
                    }
                });
                ui.vertical(|ui| {
                    match &self.best {
                        Some((_, score)) => ui.label(format!("Closest so far (difference {:.1})", if self.look_score < f32::MAX { self.look_score } else { *score })),
                        None => ui.label("Closest so far"),
                    };
                    if let Some(t) = &self.best_texture {
                        super::show_texture(ui, t, egui::vec2(half, 300.0));
                    }
                });
            });
            if let Some((settings, _)) = self.best.clone() {
                ui.separator();
                let mut recipe = settings.clone();
                let exposure = recipe.exposure_thirds.take().unwrap_or(0);
                ui.label(recipe.summary().into_iter().map(|(l, v)| format!("{l}: {v}")).collect::<Vec<_>>().join("  ·  "));
                ui.horizontal(|ui| {
                    ui.label("Name");
                    ui.text_edit_singleline(&mut self.name).with_text_menu();
                    if exposure != 0 {
                        ui.checkbox(&mut self.keep_exposure, format!("Give this photo its exposure ({})", xrp_recipes::settings::exposure_label(exposure)));
                    }
                    if ui.button("Save as a recipe").clicked() {
                        let text = xrp_recipes::Recipe::build(&self.name, "", "Found by \"Recipe from an edit\".", &recipe.to_fields());
                        let line = match state.recipes.library.as_mut().map_err(|e| e.clone()).and_then(|l| l.create(&self.name, &text)) {
                            Ok(file) => format!("Saved the matched look as {file}."),
                            Err(e) => format!("Could not save the recipe: {e}"),
                        };
                        state.log(line.clone());
                        self.message = Some(line);
                        if self.keep_exposure && exposure != 0 {
                            state.change_marks(&raf, |m| m.exposure_thirds = exposure);
                        }
                    }
                    if ui.button("Try it on the photo").on_hover_text("Puts the look on the highlighted copy, as an unsaved recipe.").clicked() {
                        state.recipes.active = None;
                        state.editor.saved = Settings::default();
                        state.editor.settings = recipe.clone();
                        state.editor.name = self.name.clone();
                        if self.keep_exposure && exposure != 0 {
                            state.change_marks(&raf, |m| m.exposure_thirds = exposure);
                        }
                        state.request_preview();
                    }
                });
            }
        });
        self.open = open;
    }

    fn stage_name(&self) -> &'static str {
        match self.stage {
            Stage::Start => "the photo as shot",
            Stage::Films => "film simulations",
            Stage::Look { .. } => "tone and colour",
            Stage::Detail { .. } => "texture",
            _ => "",
        }
    }

    pub fn target_picked(&mut self, ctx: &egui::Context, state: &mut AppState, path: &Path) {
        let picture = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| {
                if bytes.starts_with(&[0xFF, 0xD8]) {
                    crate::jpeg::decode(&bytes)
                } else {
                    image::load_from_memory(&bytes).map_err(|e| e.to_string())
                }
            });
        match picture {
            Ok(picture) => {
                let picture = picture.to_rgb8();
                self.target_texture = Some(super::texture(ctx, "edited picture", &super::shrink(&picture, 1200)));
                self.target = Some(picture);
                self.target_path = Some(path.to_path_buf());
                self.message = None;
            }
            Err(e) => {
                self.message = Some(format!("Could not read that picture: {e}"));
                state.log(format!("Recipe from an edit: could not read {}: {e}", path.display()));
            }
        }
    }

    fn start(&mut self, state: &mut AppState, renders: &mut Renders, raf: &Path) {
        let Some(target) = &self.target else { return };
        self.aspect = target.width() as f32 / target.height() as f32;
        self.target_lab = Some(lab_of(target, self.aspect));
        self.target_detail = detail(target, self.aspect);
        let model = state.info.as_ref().and_then(|i| i.exif.as_ref()).map(|e| e.model.clone()).unwrap_or_default();
        let body = xrp_recipes::bodies::find(&model);
        self.half_tones = body.is_none_or(|b| b.half_tones);
        self.newest_film = body.map(|b| b.newest_film);
        self.raf = Some(raf.to_path_buf());
        self.used = 0;
        self.best = None;
        self.best_picture = None;
        self.best_texture = None;
        self.look_score = f32::MAX;
        self.message = None;
        renders.forget(Owner::Matcher);
        // First the photo as shot, to measure how long a render takes and
        // to have something to beat.
        self.stage = Stage::Start;
        self.ask(state, renders, vec![Settings::default()], false);
    }

    /// Asks for a step's renders, within what is left of the budget.
    fn ask(&mut self, state: &AppState, renders: &mut Renders, mut batch: Vec<Settings>, large: bool) {
        let left = self.budget.saturating_sub(self.used);
        batch.truncate(left);
        if batch.is_empty() {
            self.stage = Stage::Done;
            return;
        }
        let Some(raf) = self.raf.clone() else { return };
        self.used += batch.len();
        self.scores = vec![None; batch.len()];
        self.batch_started = Some(std::time::Instant::now());
        for (index, settings) in batch.iter().enumerate() {
            let job = RecipeJob { file_name: format!("match {}", self.used + index), name: "search".into(), settings: settings.clone() };
            renders.ask(state, Owner::Matcher, index, &raf, Some(job), large);
        }
        self.batch = batch;
    }

    pub fn received(&mut self, ctx: &egui::Context, state: &mut AppState, renders: &mut Renders, index: usize, result: Result<RgbImage, String>) {
        if matches!(self.stage, Stage::Idle | Stage::Done) || index >= self.scores.len() {
            return;
        }
        let in_detail = matches!(self.stage, Stage::Detail { .. });
        let score = match &result {
            Ok(picture) => {
                let look = self.target_lab.as_ref().map(|t| difference(&lab_of(picture, self.aspect), t)).unwrap_or(f32::MAX);
                if in_detail {
                    // How far the detail is from the edit's, with the look as a tie-breaker.
                    let d = detail(picture, self.aspect).max(0.01);
                    (d / self.target_detail.max(0.01)).ln().abs() * 10.0 + look * 0.05
                } else {
                    look
                }
            }
            Err(e) => {
                self.message = Some(format!("A render failed: {e}"));
                f32::MAX
            }
        };
        self.scores[index] = Some((score, result.ok()));
        if self.scores.iter().any(|s| s.is_none()) {
            return;
        }
        // The step is complete.
        if let Some(started) = self.batch_started {
            let per = started.elapsed().as_secs_f32() / self.batch.len().max(1) as f32;
            self.seconds_per_render = 0.6 * self.seconds_per_render + 0.4 * per;
        }
        let (best_index, best_score) = self
            .scores
            .iter()
            .enumerate()
            .map(|(i, s)| (i, s.as_ref().map(|s| s.0).unwrap_or(f32::MAX)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((0, f32::MAX));
        let current = self.best.as_ref().map(|b| b.1).unwrap_or(f32::MAX);
        let improved = best_score < current;
        if improved {
            self.best = Some((self.batch[best_index].clone(), best_score));
            if let Some(Some((_, Some(picture)))) = self.scores.get(best_index) {
                self.best_texture = Some(super::texture(ctx, "closest render", &super::shrink(picture, 1200)));
                self.best_picture = Some(picture.clone());
            }
            if !in_detail {
                self.look_score = best_score;
            }
        }
        self.plan_next(state, renders, improved);
    }

    fn plan_next(&mut self, state: &AppState, renders: &mut Renders, improved: bool) {
        let best = self.best.as_ref().map(|b| b.0.clone()).unwrap_or_default();
        loop {
            self.stage = match self.stage {
                Stage::Start => Stage::Films,
                Stage::Films => Stage::Look { pass: 0, knob: 0, improved: false },
                Stage::Look { pass, knob, improved: any } => {
                    let any = any || improved;
                    if knob + 1 < LOOK_KNOBS.len() {
                        Stage::Look { pass, knob: knob + 1, improved: any }
                    } else if any && pass < 3 {
                        Stage::Look { pass: pass + 1, knob: 0, improved: false }
                    } else if self.match_detail {
                        // The detail round starts from the best look; scores change meaning.
                        self.best = self.best.take().map(|(s, _)| (s, f32::MAX));
                        Stage::Detail { knob: 0 }
                    } else {
                        Stage::Done
                    }
                }
                Stage::Detail { knob } if knob + 1 < DETAIL_KNOBS.len() => Stage::Detail { knob: knob + 1 },
                _ => Stage::Done,
            };
            let batch = match self.stage {
                Stage::Films => FILM_SIMULATIONS
                    .iter()
                    .filter(|(code, _, _)| self.newest_film.is_none_or(|n| *code <= n))
                    .map(|(code, _, _)| Settings { film_simulation: Some(*code), ..Default::default() })
                    .collect(),
                Stage::Look { knob, .. } => tries(LOOK_KNOBS[knob], &best, self.half_tones),
                Stage::Detail { knob } => {
                    let mut batch = tries(DETAIL_KNOBS[knob], &best, self.half_tones);
                    // The current best is scored again by the detail measure.
                    if knob == 0 {
                        batch.insert(0, best.clone());
                    }
                    batch
                }
                _ => return,
            };
            if batch.is_empty() {
                continue;
            }
            let large = matches!(self.stage, Stage::Detail { .. });
            self.ask(state, renders, batch, large);
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_pictures_differ_by_nothing_and_colour_shifts_count() {
        let a = RgbImage::from_fn(300, 200, |x, y| image::Rgb([(x % 255) as u8, (y % 255) as u8, 90]));
        let b = RgbImage::from_fn(300, 200, |x, y| image::Rgb([(x % 255) as u8, (y % 255) as u8, 140]));
        let (la, lb) = (lab_of(&a, 1.5), lab_of(&b, 1.5));
        assert!(difference(&la, &la) < 1e-3);
        assert!(difference(&la, &lb) > 5.0);
        // A noisy picture has more detail than a smooth one.
        let noisy = RgbImage::from_fn(300, 200, |x, y| { let v = ((x * 7919 + y * 104729) % 97) as u8 + 80; image::Rgb([v, v, v]) });
        assert!(detail(&noisy, 1.5) > detail(&a, 1.5));
    }

    #[test]
    fn tries_step_around_the_current_value_within_range() {
        let s = Settings { highlight: Some(30), ..Default::default() };
        let t = tries(Knob::Highlight, &s, true);
        let values: Vec<i32> = t.iter().map(|x| x.highlight.unwrap()).collect();
        assert!(values.contains(&35) && values.contains(&40) && values.contains(&10));
        assert!(values.iter().all(|v| (-20..=40).contains(v) && *v != 30));
        assert_eq!(tries(Knob::DynamicRange, &Settings::default(), true).len(), 3);
        assert_eq!(tries(Knob::Grain, &Settings::default(), true).len(), 5);
    }
}

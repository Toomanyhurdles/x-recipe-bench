//! A setting sweep: the highlighted copy's look developed several times,
//! with one setting stepped across its range, in a strip. The quickest way
//! to see what a setting does to this photo.

use super::{ask_save, photo_or_hint, Owner, Purpose, Renders};
use crate::state::AppState;
use crate::textdraw::{draw, fitted};
use eframe::egui;
use image::RgbImage;
use xrp_recipes::settings::{film_simulation_name, Grain, Level, WhiteBalance, FILM_SIMULATIONS};
use xrp_recipes::Settings;

/// The settings that can be swept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Param {
    #[default]
    Highlight,
    Shadow,
    Color,
    Sharpness,
    Clarity,
    NoiseReduction,
    Exposure,
    Temperature,
    ShiftRed,
    ShiftBlue,
    Grain,
    ColorChrome,
    ColorChromeBlue,
    DynamicRange,
    FilmSimulation,
}

impl Param {
    pub const ALL: [Param; 15] = [
        Param::Highlight,
        Param::Shadow,
        Param::Color,
        Param::Sharpness,
        Param::Clarity,
        Param::NoiseReduction,
        Param::Exposure,
        Param::Temperature,
        Param::ShiftRed,
        Param::ShiftBlue,
        Param::Grain,
        Param::ColorChrome,
        Param::ColorChromeBlue,
        Param::DynamicRange,
        Param::FilmSimulation,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Param::Highlight => "Highlight",
            Param::Shadow => "Shadow",
            Param::Color => "Color",
            Param::Sharpness => "Sharpness",
            Param::Clarity => "Clarity",
            Param::NoiseReduction => "Noise reduction",
            Param::Exposure => "Exposure",
            Param::Temperature => "Colour temperature",
            Param::ShiftRed => "WB shift, red",
            Param::ShiftBlue => "WB shift, blue",
            Param::Grain => "Grain",
            Param::ColorChrome => "Color Chrome",
            Param::ColorChromeBlue => "Color Chrome FX Blue",
            Param::DynamicRange => "Dynamic range",
            Param::FilmSimulation => "Film simulation",
        }
    }

    /// The steps: each as (label, settings changed from `base`).
    pub fn steps(self, base: &Settings, newest_film: Option<i32>) -> Vec<(String, Settings)> {
        let with = |f: &dyn Fn(&mut Settings)| {
            let mut s = base.clone();
            f(&mut s);
            s
        };
        let signed = |v: i32| if v > 0 { format!("+{v}") } else { v.to_string() };
        match self {
            Param::Highlight | Param::Shadow => (-2..=4)
                .map(|v| {
                    let s = with(&|s: &mut Settings| {
                        if self == Param::Highlight {
                            s.highlight = Some(v * 10)
                        } else {
                            s.shadow = Some(v * 10)
                        }
                    });
                    (signed(v), s)
                })
                .collect(),
            Param::Color | Param::Sharpness | Param::NoiseReduction => [-4, -2, 0, 2, 4]
                .into_iter()
                .map(|v| {
                    let s = with(&|s: &mut Settings| match self {
                        Param::Color => s.color = Some(v * 10),
                        Param::Sharpness => s.sharpness = Some(v * 10),
                        _ => s.noise_reduction = Some(v),
                    });
                    (signed(v), s)
                })
                .collect(),
            Param::Clarity => [-5, -3, 0, 3, 5].into_iter().map(|v| (signed(v), with(&|s: &mut Settings| s.clarity = Some(v * 10)))).collect(),
            Param::Exposure => [-6, -3, 0, 3, 6]
                .into_iter()
                .map(|v| (xrp_recipes::settings::exposure_label(v), with(&|s: &mut Settings| s.exposure_thirds = Some(v))))
                .collect(),
            Param::Temperature => [3000, 4000, 5000, 5900, 7100, 9100]
                .into_iter()
                .map(|k| (format!("{k} K"), with(&|s: &mut Settings| s.white_balance = Some(WhiteBalance::Kelvin(k)))))
                .collect(),
            Param::ShiftRed | Param::ShiftBlue => [-8, -4, 0, 4, 8]
                .into_iter()
                .map(|v| {
                    let s = with(&|s: &mut Settings| {
                        if s.white_balance.is_none() {
                            s.white_balance = Some(WhiteBalance::AsShot);
                        }
                        if self == Param::ShiftRed {
                            s.wb_shift_red = Some(v)
                        } else {
                            s.wb_shift_blue = Some(v)
                        }
                    });
                    (signed(v), s)
                })
                .collect(),
            Param::Grain => [
                ("Off", Level::Off, false),
                ("Weak, small", Level::Weak, false),
                ("Strong, small", Level::Strong, false),
                ("Weak, large", Level::Weak, true),
                ("Strong, large", Level::Strong, true),
            ]
            .into_iter()
            .map(|(label, strength, large)| (label.to_string(), with(&|s: &mut Settings| s.grain = Some(Grain { strength, large }))))
            .collect(),
            Param::ColorChrome | Param::ColorChromeBlue => [Level::Off, Level::Weak, Level::Strong]
                .into_iter()
                .map(|l| {
                    let s = with(&|s: &mut Settings| {
                        if self == Param::ColorChrome {
                            s.color_chrome = Some(l)
                        } else {
                            s.color_chrome_blue = Some(l)
                        }
                    });
                    (l.label().to_string(), s)
                })
                .collect(),
            Param::DynamicRange => [100, 200, 400].into_iter().map(|d| (format!("DR{d}"), with(&|s: &mut Settings| s.dynamic_range = Some(d)))).collect(),
            Param::FilmSimulation => FILM_SIMULATIONS
                .iter()
                .filter(|(code, _, _)| newest_film.is_none_or(|n| *code <= n))
                .map(|(code, _, _)| (film_simulation_name(*code).unwrap_or("?").to_string(), with(&|s: &mut Settings| s.film_simulation = Some(*code))))
                .collect(),
        }
    }
}

#[derive(Default)]
pub struct Sweep {
    pub open: bool,
    param: Param,
    labels: Vec<String>,
    results: Vec<Option<Result<RgbImage, String>>>,
    textures: Vec<Option<egui::TextureHandle>>,
    pub picture: Option<RgbImage>,
}

impl Sweep {
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState, renders: &mut Renders) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        super::window(ctx, "Setting sweep", 900.0).open(&mut open).show(ctx, |ui| {
            ui.label("The highlighted copy's look, developed with one setting stepped across its range.");
            let Some(raf) = photo_or_hint(ui, state) else { return };
            let busy = renders.waiting(Owner::Sweep) > 0;
            ui.horizontal(|ui| {
                ui.label("Setting");
                egui::ComboBox::from_id_salt("sweep_param").selected_text(self.param.label()).width(180.0).show_ui(ui, |ui| {
                    for p in Param::ALL {
                        ui.selectable_value(&mut self.param, p, p.label());
                    }
                });
                if ui.add_enabled(!busy, egui::Button::new("Develop the steps")).clicked() {
                    let base = state.active_job().map(|j| j.settings).unwrap_or_default();
                    let model = state.info.as_ref().and_then(|i| i.exif.as_ref()).map(|e| e.model.clone()).unwrap_or_default();
                    let newest = xrp_recipes::bodies::find(&model).map(|b| b.newest_film);
                    let steps = self.param.steps(&base, newest);
                    self.labels = steps.iter().map(|(l, _)| l.clone()).collect();
                    self.results = vec![None; steps.len()];
                    self.textures = vec![None; steps.len()];
                    self.picture = None;
                    renders.forget(Owner::Sweep);
                    for (index, (label, settings)) in steps.into_iter().enumerate() {
                        let job = crate::camera_worker::RecipeJob {
                            file_name: format!("sweep {label}"),
                            name: format!("{} {label}", self.param.label()),
                            settings,
                        };
                        renders.ask(state, Owner::Sweep, index, &raf, super::for_photo(state, &raf, Some(job)), false);
                    }
                }
                if busy {
                    ui.spinner();
                    ui.label(format!("{} of {} developed…", self.results.iter().filter(|r| r.is_some()).count(), self.results.len()));
                }
                if self.picture.is_some() && ui.button("Save strip…").clicked() {
                    let name = format!("{} sweep.jpg", self.param.label());
                    ask_save(state, Owner::Sweep, Purpose::SavePicture, "Save the strip", &name, ("Pictures", &["jpg", "png"]));
                }
            });
            egui::ScrollArea::horizontal().id_salt("sweep_strip").show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (label, texture) in self.labels.iter().zip(&self.textures) {
                        ui.vertical(|ui| {
                            match texture {
                                Some(t) => super::show_texture(ui, t, egui::vec2(260.0, 260.0)),
                                None => {
                                    ui.add_sized([260.0, 170.0], egui::Spinner::new());
                                }
                            }
                            ui.label(label);
                        });
                    }
                });
            });
        });
        self.open = open;
    }

    pub fn received(&mut self, ctx: &egui::Context, index: usize, result: Result<RgbImage, String>) {
        let Some(slot) = self.results.get_mut(index) else { return };
        let result = result.map(|p| super::shrink(&p, 640));
        if let Ok(picture) = &result {
            self.textures[index] = Some(super::texture(ctx, &format!("sweep {index}"), picture));
        }
        *slot = Some(result);
        if self.results.iter().all(|r| r.is_some()) {
            let cells: Vec<(String, RgbImage)> = self
                .labels
                .iter()
                .zip(&self.results)
                .filter_map(|(l, r)| r.as_ref().and_then(|r| r.as_ref().ok()).map(|p| (l.clone(), p.clone())))
                .collect();
            self.picture = Some(strip(self.param.label(), &cells));
        }
    }
}

/// The steps in a row, each labelled.
pub fn strip(title: &str, cells: &[(String, RgbImage)]) -> RgbImage {
    let cell_w = 480u32;
    let cell_h = cells.iter().map(|(_, p)| p.height() * cell_w / p.width().max(1)).max().unwrap_or(320);
    let (gap, label, header) = (12u32, 38u32, 60u32);
    let width = cells.len() as u32 * (cell_w + gap) + gap;
    let mut out = RgbImage::from_pixel(width, header + cell_h + label + gap, image::Rgb([245, 245, 243]));
    draw(&mut out, &fitted(title, 30.0, width as f32 - 24.0), gap as f32, 14.0, 30.0, [30, 30, 30], true);
    for (i, (name, picture)) in cells.iter().enumerate() {
        let scaled = crate::resize::resize(picture, cell_w, (picture.height() * cell_w / picture.width().max(1)).max(1), crate::resize::Quality::Best);
        let x = gap + i as u32 * (cell_w + gap);
        image::imageops::replace(&mut out, &scaled, x as i64, header as i64);
        draw(&mut out, &fitted(name, 24.0, cell_w as f32), x as f32, (header + cell_h + 6) as f32, 24.0, [40, 40, 40], false);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_setting_has_steps_that_change_only_it() {
        let base = Settings { film_simulation: Some(0x0B), ..Default::default() };
        for p in Param::ALL {
            let steps = p.steps(&base, Some(0x12));
            assert!(steps.len() >= 3, "{p:?}");
        }
        let films = Param::FilmSimulation.steps(&base, Some(0x10));
        assert_eq!(films.len(), 16, "up to Eterna");
        let highlight = Param::Highlight.steps(&base, None);
        assert_eq!(highlight[0].1.highlight, Some(-20));
        assert_eq!(highlight[0].1.film_simulation, Some(0x0B));
    }
}

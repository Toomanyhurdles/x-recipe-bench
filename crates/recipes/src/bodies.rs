//! What each Fujifilm body can do with a recipe, and what a recipe loses
//! on a body that lacks a feature.
//!
//! The table covers every body that can develop RAFs over USB. It assumes
//! each body's latest firmware. The facts come from Fujifilm's manuals and
//! firmware notes, as gathered in grawji's feature matrix
//! (github.com/p5k369/grawji, docs/feature-matrix.md); the code is ours.

use crate::settings::{film_simulation_name, Level, Settings};

/// Film simulation codes are in order of arrival, so "has every film
/// simulation up to this code" describes each body.
pub mod newest {
    pub const ACROS: i32 = 0x0F;
    pub const ETERNA: i32 = 0x10;
    pub const CLASSIC_NEG: i32 = 0x11;
    pub const BLEACH_BYPASS: i32 = 0x12;
    pub const NOSTALGIC_NEG: i32 = 0x13;
    pub const REALA_ACE: i32 = 0x14;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Body {
    /// As the camera names itself, e.g. "X-T4".
    pub model: &'static str,
    pub grain_size: bool,
    pub color_chrome: bool,
    pub color_chrome_blue: bool,
    pub clarity: bool,
    pub smooth_skin: bool,
    /// Highlight and Shadow in half steps.
    pub half_tones: bool,
    /// Custom slots C1…Cn.
    pub banks: u8,
    /// Film simulation dial positions FS1…FSn (0 for bodies without).
    pub fs_positions: u8,
    /// The newest film simulation (see [`newest`]).
    pub newest_film: i32,
    pub tiff_8: bool,
    pub tiff_16: bool,
    pub heif: bool,
}

/// Columns: grain size, colour chrome, FX blue, clarity, smooth skin,
/// half-step tones, banks, FS positions, newest film, TIFF 8, TIFF 16, HEIF.
macro_rules! body {
    ($m:expr, $gs:expr, $cc:expr, $fx:expr, $cl:expr, $sk:expr, $ht:expr, $b:expr, $fs:expr, $nf:expr, $t8:expr, $t16:expr, $he:expr) => {
        Body {
            model: $m,
            grain_size: $gs,
            color_chrome: $cc,
            color_chrome_blue: $fx,
            clarity: $cl,
            smooth_skin: $sk,
            half_tones: $ht,
            banks: $b,
            fs_positions: $fs,
            newest_film: $nf,
            tiff_8: $t8,
            tiff_16: $t16,
            heif: $he,
        }
    };
}

use newest::*;
const Y: bool = true;
const N: bool = false;

pub const BODIES: &[Body] = &[
    // X-Processor Pro
    body!("X-Pro2", N, N, N, N, N, N, 7, 0, ACROS, N, N, N),
    body!("X-T2", N, N, N, N, N, N, 7, 0, ACROS, N, N, N),
    body!("X100F", N, N, N, N, N, N, 7, 0, ACROS, N, N, N),
    body!("X-T20", N, N, N, N, N, N, 7, 0, ACROS, N, N, N),
    body!("X-E3", N, N, N, N, N, N, 7, 0, ACROS, N, N, N),
    body!("X-H1", N, N, N, N, N, N, 7, 0, ETERNA, N, N, N),
    // X-Processor 4
    body!("X-T3", N, Y, N, N, N, N, 7, 0, ETERNA, N, N, N),
    body!("X-T30", N, Y, N, N, N, N, 7, 0, ETERNA, N, N, N),
    body!("X-Pro3", Y, Y, Y, Y, N, N, 7, 0, CLASSIC_NEG, Y, Y, N),
    body!("X100V", Y, Y, Y, Y, N, N, 7, 0, CLASSIC_NEG, N, N, N),
    body!("X-T4", Y, Y, Y, Y, N, Y, 7, 0, BLEACH_BYPASS, Y, Y, N),
    body!("X-S10", Y, Y, Y, Y, N, Y, 4, 0, BLEACH_BYPASS, N, N, N),
    body!("X-E4", Y, Y, Y, Y, N, Y, 7, 0, BLEACH_BYPASS, N, N, N),
    body!("X-T30 II", Y, Y, Y, Y, N, Y, 7, 0, BLEACH_BYPASS, N, N, N),
    // X-Processor 5
    body!("X-H2S", Y, Y, Y, Y, N, Y, 7, 0, REALA_ACE, Y, Y, Y),
    body!("X-H2", Y, Y, Y, Y, Y, Y, 7, 0, REALA_ACE, Y, Y, Y),
    body!("X-T5", Y, Y, Y, Y, Y, Y, 7, 0, REALA_ACE, Y, Y, Y),
    body!("X-S20", Y, Y, Y, Y, N, Y, 4, 0, REALA_ACE, Y, Y, Y),
    body!("X100VI", Y, Y, Y, Y, Y, Y, 7, 0, REALA_ACE, Y, Y, Y),
    body!("X-T50", Y, Y, Y, Y, Y, Y, 7, 3, REALA_ACE, Y, Y, Y),
    body!("X-M5", Y, Y, Y, Y, N, Y, 4, 3, REALA_ACE, Y, Y, Y),
    body!("X-E5", Y, Y, Y, Y, Y, Y, 7, 3, REALA_ACE, Y, Y, Y),
    body!("X-T30 III", Y, Y, Y, Y, N, Y, 7, 0, REALA_ACE, Y, Y, Y),
    // GFX
    body!("GFX 50S", N, Y, N, N, Y, N, 7, 0, CLASSIC_NEG, Y, N, N),
    body!("GFX 50R", N, Y, N, N, Y, N, 7, 0, CLASSIC_NEG, Y, N, N),
    body!("GFX100", Y, Y, Y, Y, Y, Y, 7, 0, NOSTALGIC_NEG, Y, Y, N),
    body!("GFX100S", Y, Y, Y, Y, Y, Y, 6, 0, NOSTALGIC_NEG, Y, Y, N),
    body!("GFX 50S II", Y, Y, Y, Y, Y, Y, 6, 0, NOSTALGIC_NEG, Y, Y, N),
    body!("GFX100 II", Y, Y, Y, Y, Y, Y, 6, 0, REALA_ACE, Y, Y, Y),
    body!("GFX100S II", Y, Y, Y, Y, Y, Y, 6, 0, REALA_ACE, Y, Y, Y),
    body!("GFX100RF", Y, Y, Y, Y, Y, Y, 7, 0, REALA_ACE, Y, Y, Y),
];

/// "FUJIFILM X-T30 II" and "X-T30II" both become "XT30II".
pub fn normalise_model(model: &str) -> String {
    model.to_uppercase().replace("FUJIFILM", "").chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

/// The body with this model name, if it is in the table.
pub fn find(model: &str) -> Option<&'static Body> {
    let wanted = normalise_model(model);
    if wanted.is_empty() {
        return None;
    }
    BODIES.iter().find(|b| normalise_model(b.model) == wanted)
}

/// How well a recipe suits a body.
#[derive(Debug, Clone, PartialEq)]
pub struct Fit {
    /// What the body cannot do, in words ("Clarity", "REALA ACE").
    pub dropped: Vec<String>,
}

impl Fit {
    pub fn complete(&self) -> bool {
        self.dropped.is_empty()
    }
    /// "fits" or "drops Clarity, grain size".
    pub fn summary(&self) -> String {
        if self.dropped.is_empty() {
            "fits".into()
        } else {
            format!("drops {}", self.dropped.join(", "))
        }
    }
}

/// What `settings` would lose on `body`.
pub fn fit(settings: &Settings, body: &Body) -> Fit {
    let mut dropped = Vec::new();
    if let Some(film) = settings.film_simulation {
        if film > body.newest_film {
            dropped.push(film_simulation_name(film).unwrap_or("this film simulation").to_string());
        }
    }
    if settings.grain.is_some_and(|g| g.large && g.strength != Level::Off) && !body.grain_size {
        dropped.push("grain size".into());
    }
    if settings.color_chrome.is_some_and(|l| l != Level::Off) && !body.color_chrome {
        dropped.push("Color Chrome".into());
    }
    if settings.color_chrome_blue.is_some_and(|l| l != Level::Off) && !body.color_chrome_blue {
        dropped.push("Color Chrome FX Blue".into());
    }
    if settings.clarity.is_some_and(|c| c != 0) && !body.clarity {
        dropped.push("Clarity".into());
    }
    if settings.smooth_skin.is_some_and(|l| l != Level::Off) && !body.smooth_skin {
        dropped.push("Smooth Skin".into());
    }
    let half = |v: Option<i32>| v.is_some_and(|t| t % 10 != 0);
    if (half(settings.highlight) || half(settings.shadow)) && !body.half_tones {
        dropped.push("half-step tones".into());
    }
    Fit { dropped }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Grain;

    #[test]
    fn models_are_found_however_they_are_written() {
        assert_eq!(find("X-T4").unwrap().model, "X-T4");
        assert_eq!(find("FUJIFILM X-T30 II").unwrap().model, "X-T30 II");
        assert_eq!(find("GFX100S II").unwrap().banks, 6);
        assert!(find("X-T30").is_some() && find("X-T30").unwrap().model == "X-T30");
        assert!(find("Nikon Z6").is_none());
        assert!(find("").is_none());
    }

    #[test]
    fn a_body_drops_what_it_lacks() {
        let mut s = Settings::default();
        s.film_simulation = Some(newest::REALA_ACE);
        s.clarity = Some(-20);
        s.grain = Some(Grain { strength: Level::Weak, large: true });
        s.highlight = Some(-15);
        let x_t4 = find("X-T4").unwrap();
        let x_t3 = find("X-T3").unwrap();
        assert_eq!(fit(&s, x_t4).dropped, vec!["REALA ACE"]);
        assert_eq!(fit(&s, x_t3).dropped, vec!["REALA ACE", "grain size", "Clarity", "half-step tones"]);
        assert!(fit(&s, find("X-T5").unwrap()).complete());
        assert_eq!(fit(&Settings::default(), x_t3).summary(), "fits");
    }
}

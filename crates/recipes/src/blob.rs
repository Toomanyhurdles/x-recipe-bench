//! Writing recipes into the camera's settings backup, for bodies whose
//! custom slots cannot be written one setting at a time.
//!
//! Newer bodies (the X-T4 among them) offer each slot setting as its own
//! USB property, and `slot.rs` writes those. Older bodies (X100F, X-T3 and
//! their siblings) keep the slots only inside the whole-settings backup,
//! and the X-E5 keeps its film-simulation dial positions (FS1–FS3) there
//! too. For those, the app downloads the backup, changes the bytes of one
//! slot, uploads it, and reads it back to check.
//!
//! **Untested by this project**: nobody with one of these bodies has tried
//! it yet. Every offset and code below was measured on real cameras by the
//! grawji project (github.com/p5k369/grawji) and is used here as published
//! fact; the code is our own. A backup whose size is not exactly what the
//! layout expects is refused before anything is changed.

use crate::settings::{Level, Settings, WhiteBalance};

/// One change to the backup: offset and new byte.
pub type Patch = (usize, u8);

/// How a body checks its backup on restore.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Checksum {
    /// No check (X-Processor Pro bodies).
    None,
    /// A 16-bit sum stored at `at`, over the bytes from `from` to the end,
    /// leaving out `skip` (a range the camera keeps itself). A change of
    /// bytes changes the stored sum by the same amount.
    Sum16 { at: usize, from: usize, skip: (usize, usize) },
}

/// Where one body keeps its C1…Cn slots in the backup.
#[derive(Debug, Clone, PartialEq)]
pub struct BankLayout {
    pub size: usize,
    pub slots: usize,
    /// Offset of C1's film simulation byte; other fields are relative to it.
    pub first: usize,
    /// Distance between slots.
    pub stride: usize,
    pub wb_mode: isize,
    pub wb_kelvin: isize,
    pub noise_reduction: isize,
    pub dynamic_range: isize,
    pub color: isize,
    pub sharpness: isize,
    pub highlight: isize,
    pub shadow: isize,
    pub grain: isize,
    pub color_chrome: Option<isize>,
    /// Where the slot's name is (16 bytes, ASCII), on bodies whose slots have names.
    pub name: Option<isize>,
    /// Eterna is known to these bodies.
    pub eterna: bool,
    pub checksum: Checksum,
    /// Bytes the camera rewrites itself on every restore; a read-back that
    /// differs there is not a failed write.
    pub volatile: &'static [usize],
}

/// X-Processor Pro bodies, measured on the X100F.
fn gen3() -> BankLayout {
    BankLayout {
        size: 5660,
        slots: 7,
        first: 3909,
        stride: 256,
        wb_mode: -33,
        wb_kelvin: -32,
        noise_reduction: -7,
        dynamic_range: 3,
        color: 7,
        sharpness: 9,
        highlight: 10,
        shadow: 11,
        grain: 12,
        color_chrome: None,
        name: None,
        eterna: false,
        checksum: Checksum::None,
        volatile: &[],
    }
}

/// The X-T3 and X-T30, measured on the X-T3.
fn gen4_early() -> BankLayout {
    BankLayout {
        size: 33404,
        slots: 7,
        first: 31658,
        stride: 256,
        wb_mode: -34,
        wb_kelvin: -33,
        noise_reduction: -8,
        dynamic_range: 4,
        color: 9,
        sharpness: 11,
        highlight: 12,
        shadow: 13,
        grain: 15,
        color_chrome: Some(14),
        name: Some(67),
        eterna: true,
        checksum: Checksum::Sum16 { at: 176, from: 0xA8, skip: (0x7AF6, 0x7AFA) },
        volatile: &[176, 177, 248, 380, 408, 3276, 0x7AF6, 0x7AF7, 0x7AF8, 0x7AF9],
    }
}

/// The slot layout for a body, if it has been measured.
pub fn bank_layout(model: &str) -> Option<BankLayout> {
    match crate::bodies::normalise_model(model).as_str() {
        "X100F" | "XPRO2" | "XT2" | "XT20" | "XE3" => Some(gen3()),
        "XT3" | "XT30" => Some(gen4_early()),
        _ => None,
    }
}

/// Our film simulation code → the backup's, for bank slots.
fn bank_film(code: i32, eterna: bool) -> Option<u8> {
    Some(match code {
        0x01 => 0,  // Provia
        0x03 => 1,  // Astia
        0x02 => 3,  // Velvia
        0x0A => 5,  // Sepia
        0x06 => 7,  // Monochrome
        0x08 => 8,  // + R
        0x07 => 9,  // + Ye
        0x09 => 10, // + G
        0x05 => 11, // Pro Neg Std
        0x04 => 12, // Pro Neg Hi
        0x0B => 13, // Classic Chrome
        0x0C => 14, // Acros
        0x0E => 15, // Acros + R
        0x0D => 16, // Acros + Ye
        0x0F => 17, // Acros + G
        0x10 if eterna => 18,
        _ => return None,
    })
}

/// Colour, -4…+4, as these bodies store it (no formula: measured).
fn bank_color(value: i32) -> Option<u8> {
    Some(match value {
        4 => 3,
        3 => 4,
        2 => 5,
        1 => 6,
        0 => 0,
        -1 => 8,
        -2 => 7,
        -3 => 9,
        -4 => 10,
        _ => return None,
    })
}

/// Our white balance code → the bank's. Custom white balances were not measured.
fn bank_wb(code: i32) -> Option<u8> {
    Some(match code {
        0x0002 => 0,
        0x0004 => 1,
        0x8006 => 2,
        0x8001 => 3,
        0x8002 => 4,
        0x8003 => 5,
        0x0006 => 6,
        0x0008 => 7,
        crate::settings::WB_TEMPERATURE => 8,
        _ => return None,
    })
}

/// The colour temperatures the camera offers, warmest first.
pub const KELVIN_STEPS: &[i32] = &[
    2500, 2550, 2650, 2700, 2800, 2850, 2950, 3000, 3100, 3200, 3300, 3400, 3600, 3700, 3800, 4000, 4200, 4300,
    4500, 4800, 5000, 5300, 5600, 5900, 6300, 6700, 7100, 7700, 8300, 9100, 10000,
];

/// Banks store a colour temperature as its place in the list counted from 10000 K down.
fn kelvin_index(kelvin: i32) -> u8 {
    let nearest = KELVIN_STEPS.iter().enumerate().min_by_key(|(_, k)| (*k - kelvin).abs()).map(|(i, _)| i).unwrap_or(0);
    (KELVIN_STEPS.len() - 1 - nearest) as u8
}

fn level_code(level: Level) -> u8 {
    match level {
        Level::Off => 0,
        Level::Weak => 1,
        Level::Strong => 2,
    }
}

/// Grain is stored strong 0, weak 1, off 2.
fn grain_code(level: Level) -> u8 {
    match level {
        Level::Strong => 0,
        Level::Weak => 1,
        Level::Off => 2,
    }
}

fn whole(tenths: i32) -> i32 {
    (tenths as f32 / 10.0).round() as i32
}

/// The changes that put `settings` into slot `slot` (0 = C1), and what
/// could not be stored. Settings the recipe leaves out are not touched.
pub fn bank_patches(layout: &BankLayout, slot: usize, settings: &Settings) -> Result<(Vec<Patch>, Vec<String>), String> {
    if slot >= layout.slots {
        return Err(format!("This camera has no slot C{}.", slot + 1));
    }
    let base = (layout.first + slot * layout.stride) as isize;
    let at = |rel: isize| (base + rel) as usize;
    let mut patches = Vec::new();
    let mut dropped = Vec::new();
    let mut put = |rel: isize, value: i32, what: &str, dropped: &mut Vec<String>| {
        if (0..=255).contains(&value) {
            patches.push((at(rel), value as u8));
        } else {
            dropped.push(what.to_string());
        }
    };
    if let Some(film) = settings.film_simulation {
        match bank_film(film, layout.eterna) {
            Some(code) => put(0, code as i32, "film simulation", &mut dropped),
            None => dropped.push("this film simulation".into()),
        }
    }
    if let Some(c) = settings.color {
        match bank_color(whole(c)) {
            Some(code) => put(layout.color, code as i32, "Color", &mut dropped),
            None => dropped.push("Color".into()),
        }
    }
    let tone = |t: i32| 4 - whole(t);
    if let Some(h) = settings.highlight {
        put(layout.highlight, tone(h), "Highlight", &mut dropped);
        if h % 10 != 0 {
            dropped.push("half-step Highlight (rounded)".into());
        }
    }
    if let Some(s) = settings.shadow {
        put(layout.shadow, tone(s), "Shadow", &mut dropped);
        if s % 10 != 0 {
            dropped.push("half-step Shadow (rounded)".into());
        }
    }
    if let Some(s) = settings.sharpness {
        put(layout.sharpness, tone(s), "Sharpness", &mut dropped);
    }
    if let Some(nr) = settings.noise_reduction {
        put(layout.noise_reduction, nr + 4, "Noise Reduction", &mut dropped);
    }
    if let Some(grain) = settings.grain {
        put(layout.grain, grain_code(grain.strength) as i32, "Grain", &mut dropped);
        if grain.large && grain.strength != Level::Off {
            dropped.push("grain size".into());
        }
    }
    match settings.dynamic_range {
        Some(100) => put(layout.dynamic_range, 1, "Dynamic Range", &mut dropped),
        Some(200) => put(layout.dynamic_range, 2, "Dynamic Range", &mut dropped),
        Some(400) => put(layout.dynamic_range, 3, "Dynamic Range", &mut dropped),
        Some(_) => dropped.push("Dynamic Range".into()),
        None => {}
    }
    match (settings.color_chrome, layout.color_chrome) {
        (Some(level), Some(rel)) => put(rel, level_code(level) as i32, "Color Chrome", &mut dropped),
        (Some(level), None) if level != Level::Off => dropped.push("Color Chrome".into()),
        _ => {}
    }
    match settings.white_balance {
        Some(WhiteBalance::Kelvin(k)) => {
            put(layout.wb_mode, 8, "White Balance", &mut dropped);
            put(layout.wb_kelvin, kelvin_index(k) as i32, "colour temperature", &mut dropped);
        }
        Some(WhiteBalance::Mode(code)) => match bank_wb(code) {
            Some(c) => put(layout.wb_mode, c as i32, "White Balance", &mut dropped),
            None => dropped.push("this White Balance".into()),
        },
        _ => {}
    }
    for (what, present) in [
        ("Color Chrome FX Blue", settings.color_chrome_blue.is_some_and(|l| l != Level::Off)),
        ("Clarity", settings.clarity.is_some_and(|c| c != 0)),
        ("Smooth Skin", settings.smooth_skin.is_some_and(|l| l != Level::Off)),
        ("WB shift", settings.wb_shift_red.unwrap_or(0) != 0 || settings.wb_shift_blue.unwrap_or(0) != 0),
        ("monochrome toning", settings.mono_warm_cool.unwrap_or(0) != 0 || settings.mono_magenta_green.unwrap_or(0) != 0),
    ] {
        if present {
            dropped.push(what.into());
        }
    }
    Ok((patches, dropped))
}

/// The changes that name slot `slot`, on bodies whose slots have names.
pub fn name_patches(layout: &BankLayout, slot: usize, blob: &[u8], name: &str) -> Vec<Patch> {
    let Some(rel) = layout.name else { return Vec::new() };
    let start = ((layout.first + slot * layout.stride) as isize + rel) as usize;
    const FIELD: usize = 16;
    let text: Vec<u8> = name.bytes().filter(|b| (b' '..=b'~').contains(b)).take(FIELD - 1).collect();
    let old_len = blob.get(start..start + FIELD).map(|f| f.iter().position(|b| *b == 0).unwrap_or(FIELD)).unwrap_or(0);
    let clear = old_len.max(text.len() + 1).min(FIELD);
    (0..clear).map(|i| (start + i, text.get(i).copied().unwrap_or(0))).collect()
}

/// The names of the slots, where the body keeps them.
pub fn bank_names(layout: &BankLayout, blob: &[u8]) -> Vec<String> {
    let Some(rel) = layout.name else { return Vec::new() };
    if blob.len() != layout.size {
        return Vec::new();
    }
    (0..layout.slots)
        .map(|slot| {
            let start = ((layout.first + slot * layout.stride) as isize + rel) as usize;
            let field = &blob[start..start + 16];
            let end = field.iter().position(|b| *b == 0).unwrap_or(16);
            String::from_utf8_lossy(&field[..end]).to_string()
        })
        .collect()
}

/// Applies patches to a copy of `blob` and keeps its checksum right.
pub fn apply(blob: &[u8], expected_size: usize, checksum: Checksum, patches: &[Patch]) -> Result<Vec<u8>, String> {
    if blob.len() != expected_size {
        return Err(format!(
            "The camera's settings backup is {} bytes, not the {expected_size} this layout was measured on, so nothing was changed.",
            blob.len()
        ));
    }
    let mut out = blob.to_vec();
    let mut delta: i64 = 0;
    for &(at, value) in patches {
        let counted = match checksum {
            Checksum::None => false,
            Checksum::Sum16 { at: sum_at, from, skip } => {
                at >= from && !(sum_at..sum_at + 2).contains(&at) && !(skip.0..skip.1).contains(&at)
            }
        };
        if counted {
            delta += value as i64 - out[at] as i64;
        }
        out[at] = value;
    }
    if let Checksum::Sum16 { at, .. } = checksum {
        let stored = u16::from_le_bytes([out[at], out[at + 1]]) as i64;
        let new = (stored + delta).rem_euclid(0x10000) as u16;
        out[at..at + 2].copy_from_slice(&new.to_le_bytes());
    }
    Ok(out)
}

/// The patches the camera did not keep, judged from a backup read after
/// the restore (bytes the camera rewrites itself are ignored).
pub fn not_kept(patches: &[Patch], after: &[u8], volatile: &[usize]) -> Vec<usize> {
    patches
        .iter()
        .filter(|(at, value)| !volatile.contains(at) && after.get(*at) != Some(value))
        .map(|(at, _)| *at)
        .collect()
}

/// Where the X-E5 keeps its film-simulation dial positions. Each setting
/// is a small array, FS1 first; `step` is the distance between positions.
#[derive(Debug, Clone, PartialEq)]
pub struct DialLayout {
    pub size: usize,
    pub positions: usize,
    pub checksum: Checksum,
    pub film: (usize, usize),
    pub wb_kelvin: (usize, usize),
    pub wb_mode: usize,
    pub noise_reduction: usize,
    pub clarity: usize,
    pub dynamic_range: usize,
    pub color: usize,
    pub sharpness: usize,
    pub highlight: usize,
    pub shadow: usize,
    pub color_chrome: usize,
    pub color_chrome_blue: usize,
    pub grain: usize,
    pub grain_size: usize,
    pub smooth_skin: usize,
    pub wb_shift_red: usize,
    pub wb_shift_blue: usize,
}

pub fn dial_layout(model: &str) -> Option<DialLayout> {
    (crate::bodies::normalise_model(model) == "XE5").then(|| DialLayout {
        size: 70524,
        positions: 3,
        // The sum is stored at 0x120; patches change it by their byte change.
        checksum: Checksum::Sum16 { at: 0x120, from: 0, skip: (0, 0) },
        film: (1991, 3),
        wb_kelvin: (34704, 2),
        wb_mode: 34716,
        noise_reduction: 34722,
        clarity: 34728,
        dynamic_range: 34743,
        color: 34752,
        sharpness: 34758,
        highlight: 34764,
        shadow: 34770,
        color_chrome: 34776,
        color_chrome_blue: 34779,
        grain: 34782,
        grain_size: 34785,
        smooth_skin: 34788,
        wb_shift_red: 34864,
        wb_shift_blue: 34870,
    })
}

fn dial_film(code: i32) -> Option<u8> {
    Some(match code {
        0x01 => 0x01,
        0x03 => 0x02,
        0x02 => 0x04,
        0x0A => 0x06,
        0x06 => 0x09,
        0x08 => 0x0A,
        0x07 => 0x0B,
        0x09 => 0x0C,
        0x05 => 0x0D,
        0x04 => 0x0E,
        0x0B => 0x0F,
        0x11 => 0x10,
        0x13 => 0x11,
        0x14 => 0x12,
        0x10 => 0x13,
        0x12 => 0x14,
        0x0C => 0x16,
        0x0E => 0x17,
        0x0D => 0x18,
        0x0F => 0x19,
        _ => return None,
    })
}

fn dial_wb(code: i32) -> Option<u8> {
    Some(match code {
        0x0002 => 0x00,
        0x0004 => 0x03,
        0x8006 => 0x04,
        0x8001 => 0x05,
        0x8002 => 0x06,
        0x8003 => 0x07,
        0x0006 => 0x08,
        0x0008 => 0x09,
        crate::settings::WB_TEMPERATURE => 0x0A,
        _ => return None,
    })
}

/// The changes that put `settings` on dial position `position` (0 = FS1).
pub fn dial_patches(layout: &DialLayout, position: usize, settings: &Settings) -> Result<(Vec<Patch>, Vec<String>), String> {
    if position >= layout.positions {
        return Err(format!("This camera has no dial position FS{}.", position + 1));
    }
    let mut patches = Vec::new();
    // Out-of-range values (filled by `put`) and settings with no code here.
    let mut out_of_range = Vec::new();
    let mut dropped: Vec<String> = Vec::new();
    let mut kelvin: Option<i32> = None;
    let mut put = |at: usize, value: i32, what: &str| {
        if (0..=255).contains(&value) {
            patches.push((at + position, value as u8));
        } else {
            out_of_range.push(what.to_string());
        }
    };
    if let Some(film) = settings.film_simulation {
        match dial_film(film) {
            Some(code) => put(layout.film.0 + position * (layout.film.1 - 1), code as i32, "film simulation"),
            None => dropped.push("this film simulation".into()),
        }
    }
    match settings.dynamic_range {
        Some(100) => put(layout.dynamic_range, 1, "Dynamic Range"),
        Some(200) => put(layout.dynamic_range, 2, "Dynamic Range"),
        Some(400) => put(layout.dynamic_range, 3, "Dynamic Range"),
        Some(_) => dropped.push("Dynamic Range".into()),
        None => {}
    }
    if let Some(nr) = settings.noise_reduction {
        put(layout.noise_reduction, nr + 4, "Noise Reduction");
    }
    if let Some(c) = settings.clarity {
        put(layout.clarity, whole(c) + 6, "Clarity");
    }
    if let Some(c) = settings.color {
        put(layout.color, 7 - whole(c), "Color");
    }
    if let Some(s) = settings.sharpness {
        put(layout.sharpness, 4 - whole(s), "Sharpness");
    }
    // Half steps: stored as (value + 2) × 2.
    let tone = |t: i32| ((t as f32 / 10.0 + 2.0) * 2.0).round() as i32;
    if let Some(h) = settings.highlight {
        put(layout.highlight, tone(h), "Highlight");
    }
    if let Some(s) = settings.shadow {
        put(layout.shadow, tone(s), "Shadow");
    }
    if let Some(l) = settings.color_chrome {
        put(layout.color_chrome, level_code(l) as i32, "Color Chrome");
    }
    if let Some(l) = settings.color_chrome_blue {
        put(layout.color_chrome_blue, level_code(l) as i32, "Color Chrome FX Blue");
    }
    if let Some(l) = settings.smooth_skin {
        put(layout.smooth_skin, level_code(l) as i32, "Smooth Skin");
    }
    if let Some(g) = settings.grain {
        put(layout.grain, grain_code(g.strength) as i32, "Grain");
        if g.strength != Level::Off {
            put(layout.grain_size, g.large as i32, "grain size");
        }
    }
    let shifts = |patches_put: &mut dyn FnMut(usize, i32, &str)| {
        patches_put(layout.wb_shift_red, 9 - settings.wb_shift_red.unwrap_or(0), "WB shift");
        patches_put(layout.wb_shift_blue, 9 - settings.wb_shift_blue.unwrap_or(0), "WB shift");
    };
    match settings.white_balance {
        Some(WhiteBalance::Kelvin(k)) => {
            put(layout.wb_mode, 0x0A, "White Balance");
            shifts(&mut put);
            kelvin = Some(k);
        }
        Some(WhiteBalance::Mode(code)) => match dial_wb(code) {
            Some(c) => {
                put(layout.wb_mode, c as i32, "White Balance");
                shifts(&mut put);
            }
            None => dropped.push("this White Balance".into()),
        },
        _ => {}
    }
    if settings.mono_warm_cool.unwrap_or(0) != 0 || settings.mono_magenta_green.unwrap_or(0) != 0 {
        dropped.push("monochrome toning (not written to dial positions yet)".into());
    }
    if settings.exposure_thirds.unwrap_or(0) != 0 {
        dropped.push("exposure".into());
    }
    drop(put);
    // Kelvin is two bytes, little-endian, per position.
    if let Some(k) = kelvin {
        let at = layout.wb_kelvin.0 + position * layout.wb_kelvin.1;
        let k = (k.clamp(2500, 10000) as u16).to_le_bytes();
        patches.push((at, k[0]));
        patches.push((at + 1, k[1]));
    }
    out_of_range.extend(dropped);
    Ok((patches, out_of_range))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Grain;

    fn recipe() -> Settings {
        let mut s = Settings::default();
        s.film_simulation = Some(0x0B); // Classic Chrome
        s.color = Some(-20);
        s.highlight = Some(-10);
        s.shadow = Some(20);
        s.noise_reduction = Some(-4);
        s.grain = Some(Grain { strength: Level::Weak, large: false });
        s.dynamic_range = Some(400);
        s.white_balance = Some(WhiteBalance::Kelvin(5000));
        s.clarity = Some(-20);
        s
    }

    #[test]
    fn a_recipe_becomes_the_measured_bytes_on_an_x100f() {
        let layout = bank_layout("X100F").unwrap();
        let (patches, dropped) = bank_patches(&layout, 1, &recipe()).unwrap();
        let base = 3909 + 256;
        let get = |rel: isize| patches.iter().find(|(at, _)| *at == (base as isize + rel) as usize).map(|(_, v)| *v);
        assert_eq!(get(0), Some(13), "Classic Chrome");
        assert_eq!(get(7), Some(7), "colour -2");
        assert_eq!(get(10), Some(5), "highlight -1 → 4 - (-1)");
        assert_eq!(get(11), Some(2));
        assert_eq!(get(-7), Some(0), "noise reduction -4");
        assert_eq!(get(12), Some(1), "weak grain");
        assert_eq!(get(3), Some(3), "DR400");
        assert_eq!(get(-33), Some(8), "colour temperature mode");
        assert_eq!(get(-32), Some(10), "5000 K is tenth from 10000 K down");
        assert_eq!(dropped, vec!["Clarity"]);
        assert!(bank_patches(&layout, 7, &recipe()).is_err());
    }

    #[test]
    fn the_checksum_moves_with_the_bytes_and_the_size_is_guarded() {
        let layout = bank_layout("X-T3").unwrap();
        let mut blob = vec![1u8; layout.size];
        blob[176] = 0x10;
        blob[177] = 0x00;
        let patches = vec![(1000, 4u8), (0x7AF7, 9u8)];
        let out = apply(&blob, layout.size, layout.checksum, &patches).unwrap();
        // +3 counted; the change inside the skipped range is not.
        assert_eq!(u16::from_le_bytes([out[176], out[177]]), 0x13);
        assert!(apply(&blob[..100], layout.size, layout.checksum, &patches).is_err());
        assert_eq!(not_kept(&patches, &out, layout.volatile), Vec::<usize>::new());
        let mut lost = out.clone();
        lost[1000] = 1;
        assert_eq!(not_kept(&patches, &lost, layout.volatile), vec![1000]);
    }

    #[test]
    fn names_are_written_and_read_on_bodies_that_have_them() {
        let layout = bank_layout("X-T30").unwrap();
        let mut blob = vec![0u8; layout.size];
        let patches = name_patches(&layout, 2, &blob, "Kodak Gold ✓");
        for (at, v) in &patches {
            blob[*at] = *v;
        }
        assert_eq!(bank_names(&layout, &blob)[2], "Kodak Gold ");
        assert!(name_patches(&bank_layout("X100F").unwrap(), 0, &blob, "x").is_empty());
    }

    #[test]
    fn dial_positions_use_their_own_codes() {
        let layout = dial_layout("X-E5").unwrap();
        let (patches, dropped) = dial_patches(&layout, 1, &recipe()).unwrap();
        let get = |at: usize| patches.iter().find(|(a, _)| *a == at).map(|(_, v)| *v);
        assert_eq!(get(1991 + 3), Some(0x0F), "Classic Chrome on FS2 (step 3)");
        assert_eq!(get(34752 + 1), Some(9), "colour -2 → 7 - (-2)");
        assert_eq!(get(34764 + 1), Some(2), "highlight -1 → (−1 + 2) × 2");
        assert_eq!(get(34728 + 1), Some(4), "clarity -2 → -2 + 6");
        assert_eq!(get(34704 + 2), Some(0x88), "5000 K low byte");
        assert_eq!(get(34704 + 3), Some(0x13), "5000 K high byte");
        assert!(dropped.is_empty());
        assert!(dial_layout("X-T4").is_none());
    }
}

//! Drawing text into pictures (recipe cards, contact sheets, comparisons),
//! with the font egui itself uses (Ubuntu Light, from epaint_default_fonts),
//! so the pictures look like the app.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use image::{Rgb, RgbImage};

fn font() -> FontRef<'static> {
    FontRef::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT).expect("egui's own font loads")
}

/// How wide `text` is at `size` pixels.
pub fn width(text: &str, size: f32) -> f32 {
    let font = font();
    let scaled = font.as_scaled(PxScale::from(size));
    let mut x = 0.0;
    let mut previous = None;
    for c in text.chars() {
        let id = scaled.glyph_id(c);
        if let Some(p) = previous {
            x += scaled.kern(p, id);
        }
        x += scaled.h_advance(id);
        previous = Some(id);
    }
    x
}

/// Draws `text` with its top-left corner at (x, y), blending into the
/// picture. A heavier look is made by drawing twice, a pixel apart.
pub fn draw(image: &mut RgbImage, text: &str, x: f32, y: f32, size: f32, colour: [u8; 3], bold: bool) {
    let font = font();
    let scaled = font.as_scaled(PxScale::from(size));
    let mut pen = x;
    let baseline = y + scaled.ascent();
    let mut previous = None;
    for c in text.chars() {
        let id = scaled.glyph_id(c);
        if let Some(p) = previous {
            pen += scaled.kern(p, id);
        }
        let glyph = id.with_scale_and_position(PxScale::from(size), ab_glyph::point(pen, baseline));
        pen += scaled.h_advance(id);
        previous = Some(id);
        let Some(outlined) = font.outline_glyph(glyph) else { continue };
        let bounds = outlined.px_bounds();
        for offset in if bold { &[0.0, 1.0][..] } else { &[0.0][..] } {
            outlined.draw(|gx, gy, coverage| {
                let px = bounds.min.x as i32 + gx as i32 + (*offset as i32);
                let py = bounds.min.y as i32 + gy as i32;
                if px < 0 || py < 0 || px >= image.width() as i32 || py >= image.height() as i32 {
                    return;
                }
                let pixel = image.get_pixel_mut(px as u32, py as u32);
                let a = coverage.clamp(0.0, 1.0);
                for i in 0..3 {
                    pixel[i] = (pixel[i] as f32 * (1.0 - a) + colour[i] as f32 * a).round() as u8;
                }
            });
        }
    }
}

/// `text` cut to fit `max_width` pixels, with "…" when cut.
pub fn fitted(text: &str, size: f32, max_width: f32) -> String {
    if width(text, size) <= max_width {
        return text.to_string();
    }
    let mut out: String = text.to_string();
    while !out.is_empty() && width(&format!("{out}…"), size) > max_width {
        out.pop();
    }
    format!("{}…", out.trim_end())
}

/// Words of `text` broken into lines no wider than `max_width`.
pub fn wrapped(text: &str, size: f32, max_width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if width(&candidate, size) > max_width && !line.is_empty() {
            lines.push(std::mem::take(&mut line));
            line = word.to_string();
        } else {
            line = candidate;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// A filled rectangle.
pub fn fill(image: &mut RgbImage, x: u32, y: u32, w: u32, h: u32, colour: [u8; 3]) {
    for py in y..(y + h).min(image.height()) {
        for px in x..(x + w).min(image.width()) {
            image.put_pixel(px, py, Rgb(colour));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_drawn_and_measured() {
        let mut img = RgbImage::from_pixel(200, 40, Rgb([255, 255, 255]));
        draw(&mut img, "Classic Chrome", 4.0, 4.0, 20.0, [0, 0, 0], false);
        assert!(img.pixels().any(|p| p[0] < 100), "some dark pixels");
        assert!(width("Classic Chrome", 20.0) > width("Classic", 20.0));
        assert!(fitted("A very long recipe name indeed", 20.0, 80.0).ends_with('…'));
        assert_eq!(wrapped("one two three four", 20.0, 60.0).len() > 1, true);
    }
}

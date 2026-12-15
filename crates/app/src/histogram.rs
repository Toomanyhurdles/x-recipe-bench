//! The histogram: how many pixels there are at each level of red, green,
//! blue and brightness, counted once when a picture arrives and drawn in the
//! Histogram flyout.

use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, Shape, Stroke, Ui, Vec2};

/// About this many pixels are counted; more would not change the shape.
const SAMPLES: usize = 600_000;

#[derive(Debug, Clone)]
pub struct Histogram {
    pub red: [u32; 256],
    pub green: [u32; 256],
    pub blue: [u32; 256],
    /// Brightness as the eye sees it (Rec. 709 weights).
    pub light: [u32; 256],
    /// How many pixels were counted.
    pub total: u32,
}

impl Histogram {
    pub fn of(image: &ColorImage) -> Histogram {
        let mut h = Histogram { red: [0; 256], green: [0; 256], blue: [0; 256], light: [0; 256], total: 0 };
        let step = (image.pixels.len() / SAMPLES).max(1);
        for p in image.pixels.iter().step_by(step) {
            let [r, g, b, _] = p.to_array();
            h.red[r as usize] += 1;
            h.green[g as usize] += 1;
            h.blue[b as usize] += 1;
            let y = 0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32;
            h.light[y.round().clamp(0.0, 255.0) as usize] += 1;
            h.total += 1;
        }
        h
    }

    /// Share of pixels with a channel at full white (255) or full black (0).
    pub fn clipped(&self) -> (f32, f32) {
        let total = self.total.max(1) as f32;
        let high = self.red[255].max(self.green[255]).max(self.blue[255]) as f32 / total;
        let low = self.light[0] as f32 / total;
        (high, low)
    }
}

/// Draws the histogram filling `size`: brightness as a grey area, red, green
/// and blue as lines on top, and a mark at either end when detail is lost.
pub fn draw(ui: &mut Ui, histogram: &Histogram, size: Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3.0, ui.visuals().extreme_bg_color);
    let inner = rect.shrink(4.0);

    // The tallest bar sets the scale, ignoring the two end bins, which
    // clipped pictures pile up in and would flatten everything else.
    let peak = [&histogram.red, &histogram.green, &histogram.blue, &histogram.light]
        .iter()
        .flat_map(|c| c[1..255].iter())
        .copied()
        .max()
        .unwrap_or(1)
        .max(1) as f32;
    let point = |i: usize, count: u32| {
        let x = inner.left() + inner.width() * i as f32 / 255.0;
        // A square root keeps small counts visible next to big ones.
        let y = inner.bottom() - inner.height() * ((count as f32 / peak).min(1.0)).sqrt();
        Pos2::new(x, y)
    };

    // Brightness: a filled area, drawn as thin columns.
    let grey = ui.visuals().weak_text_color().gamma_multiply(0.45);
    for (i, &count) in histogram.light.iter().enumerate() {
        let top = point(i, count);
        let width = inner.width() / 255.0 + 0.5;
        painter.rect_filled(Rect::from_min_max(Pos2::new(top.x - width / 2.0, top.y), Pos2::new(top.x + width / 2.0, inner.bottom())), 0.0, grey);
    }
    // Red, green and blue: lines.
    for (channel, colour) in [
        (&histogram.red, Color32::from_rgb(230, 70, 70)),
        (&histogram.green, Color32::from_rgb(80, 200, 90)),
        (&histogram.blue, Color32::from_rgb(80, 130, 240)),
    ] {
        let points: Vec<Pos2> = channel.iter().enumerate().map(|(i, &c)| point(i, c)).collect();
        painter.add(Shape::line(points, Stroke::new(1.3, colour.gamma_multiply(0.9))));
    }

    // Lost detail: a bar at the edge when more than 0.5 % of pixels are clipped.
    let (high, low) = histogram.clipped();
    if high > 0.005 {
        painter.rect_filled(Rect::from_min_max(Pos2::new(rect.right() - 4.0, rect.top()), rect.right_bottom()), 0.0, Color32::from_rgb(240, 90, 60));
    }
    if low > 0.005 {
        painter.rect_filled(Rect::from_min_max(rect.left_top(), Pos2::new(rect.left() + 4.0, rect.bottom())), 0.0, Color32::from_rgb(70, 120, 240));
    }
}

/// Marks for clipping: red where a channel is at its top (lost
/// highlights), blue where every channel is at the bottom (crushed
/// shadows), see-through elsewhere. Drawn over the photo.
pub fn clipping_overlay(image: &ColorImage) -> ColorImage {
    let pixels = image
        .pixels
        .iter()
        .map(|p| {
            let [r, g, b, _] = p.to_array();
            if r >= 254 || g >= 254 || b >= 254 {
                Color32::from_rgba_unmultiplied(255, 0, 0, 210)
            } else if r <= 2 && g <= 2 && b <= 2 {
                Color32::from_rgba_unmultiplied(0, 90, 255, 210)
            } else {
                Color32::TRANSPARENT
            }
        })
        .collect();
    ColorImage::new(image.size, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_levels_and_clipping() {
        let mut image = ColorImage::filled([10, 10], Color32::from_rgb(255, 255, 255));
        for p in image.pixels.iter_mut().take(50) {
            *p = Color32::from_rgb(0, 0, 0);
        }
        let h = Histogram::of(&image);
        assert_eq!(h.total, 100);
        assert_eq!((h.light[255], h.light[0]), (50, 50));
        assert_eq!(h.clipped(), (0.5, 0.5));
    }
}

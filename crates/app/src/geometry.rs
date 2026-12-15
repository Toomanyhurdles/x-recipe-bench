//! Finding how much a photo should be turned to level it, and how much its
//! converging lines should be straightened, from the straight edges in it.
//!
//! The method is this project's own. Strong edges are found with a Sobel
//! filter. For each trial angle, the edge points are projected across the
//! direction a straight line would run at that angle and counted in
//! one-pixel strips: when the angle is right, the points of each straight
//! edge fall into the same strip, so the sum of the squared counts peaks.
//! Horizontal and vertical edges are scored separately and added.
//! For perspective, the same score is taken after undoing a trial
//! correction, and the correction that makes the vertical (or horizontal)
//! edges most parallel wins.

use crate::photo::Crop;
use image::{GrayImage, RgbImage};

/// The long side the photo is shrunk to before looking for edges.
const WORK_SIDE: u32 = 640;

/// An edge point: position in pixels of the shrunk photo.
#[derive(Debug, Clone, Copy)]
struct Point {
    x: f32,
    y: f32,
}

/// The edge points of a photo, split into those of roughly horizontal and
/// roughly vertical edges.
pub struct Edges {
    width: f32,
    height: f32,
    horizontal: Vec<Point>,
    vertical: Vec<Point>,
}

impl Edges {
    pub fn of(photo: &RgbImage) -> Edges {
        let gray = image::imageops::grayscale(photo);
        let scale = WORK_SIDE as f32 / gray.width().max(gray.height()) as f32;
        let gray = if scale < 1.0 {
            let (w, h) = ((gray.width() as f32 * scale) as u32, (gray.height() as f32 * scale) as u32);
            image::imageops::resize(&gray, w.max(8), h.max(8), image::imageops::FilterType::Triangle)
        } else {
            gray
        };
        Edges::of_gray(&gray)
    }

    fn of_gray(gray: &GrayImage) -> Edges {
        let (w, h) = (gray.width() as i32, gray.height() as i32);
        let at = |x: i32, y: i32| gray.get_pixel(x.clamp(0, w - 1) as u32, y.clamp(0, h - 1) as u32)[0] as f32;
        let mut strong: Vec<(f32, Point, bool)> = Vec::new();
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let gx = (at(x + 1, y - 1) + 2.0 * at(x + 1, y) + at(x + 1, y + 1)) - (at(x - 1, y - 1) + 2.0 * at(x - 1, y) + at(x - 1, y + 1));
                let gy = (at(x - 1, y + 1) + 2.0 * at(x, y + 1) + at(x + 1, y + 1)) - (at(x - 1, y - 1) + 2.0 * at(x, y - 1) + at(x + 1, y - 1));
                let magnitude = (gx * gx + gy * gy).sqrt();
                if magnitude < 60.0 {
                    continue;
                }
                // Within 20° of horizontal (the gradient points up or down) or of vertical.
                const TAN_20: f32 = 0.364;
                let point = Point { x: x as f32, y: y as f32 };
                if gx.abs() < gy.abs() * TAN_20 {
                    strong.push((magnitude, point, true));
                } else if gy.abs() < gx.abs() * TAN_20 {
                    strong.push((magnitude, point, false));
                }
            }
        }
        // Keep the strongest, so busy textures (grass, foliage) count less.
        strong.sort_by(|a, b| b.0.total_cmp(&a.0));
        strong.truncate(30_000);
        let (mut horizontal, mut vertical) = (Vec::new(), Vec::new());
        for (_, point, is_horizontal) in strong {
            if is_horizontal {
                horizontal.push(point);
            } else {
                vertical.push(point);
            }
        }
        Edges { width: w as f32, height: h as f32, horizontal, vertical }
    }

    /// How well the points line up along lines across `normal` (unit vector):
    /// the sum of squared counts per one-pixel strip, per point.
    fn concentration(points: impl Iterator<Item = (f32, f32)>, normal: (f32, f32), span: f32) -> f32 {
        let size = (span * 2.0) as usize + 4;
        let mut bins = vec![0u32; size];
        let mut n = 0u32;
        for (x, y) in points {
            let rho = x * normal.0 + y * normal.1 + span;
            if rho >= 0.0 && (rho as usize) < size {
                bins[rho as usize] += 1;
                n += 1;
            }
        }
        if n < 20 {
            return 0.0;
        }
        bins.iter().map(|c| (*c as f32) * (*c as f32)).sum::<f32>() / n as f32
    }

    /// The level score for a tilt of `alpha` degrees (clockwise).
    fn level_score(&self, alpha: f32) -> f32 {
        let (s, c) = alpha.to_radians().sin_cos();
        let span = self.width.hypot(self.height);
        let horizontal = Edges::concentration(self.horizontal.iter().map(|p| (p.x, p.y)), (-s, c), span);
        let vertical = Edges::concentration(self.vertical.iter().map(|p| (p.x, p.y)), (c, s), span);
        horizontal + vertical
    }

    /// Up to three tilts that would level the photo, best first, as values
    /// for [`Crop::angle`] (degrees). Empty if the photo has too few edges.
    pub fn level_suggestions(&self) -> Vec<f32> {
        if self.horizontal.len() + self.vertical.len() < 50 {
            return Vec::new();
        }
        let steps: Vec<f32> = (-150..=150).map(|i| i as f32 / 10.0).collect();
        let scores: Vec<f32> = steps.iter().map(|a| self.level_score(*a)).collect();
        // Smooth a little, then take the peaks; a small correction is
        // preferred when two are about as good.
        let smooth: Vec<f32> = (0..scores.len())
            .map(|i| {
                let lo = i.saturating_sub(2);
                let hi = (i + 3).min(scores.len());
                scores[lo..hi].iter().sum::<f32>() / (hi - lo) as f32
            })
            .collect();
        let mut peaks: Vec<(f32, f32)> = (1..smooth.len() - 1)
            .filter(|&i| smooth[i] >= smooth[i - 1] && smooth[i] >= smooth[i + 1])
            .map(|i| (steps[i], smooth[i] * (1.0 - 0.01 * steps[i].abs())))
            .collect();
        peaks.sort_by(|a, b| b.1.total_cmp(&a.1));
        let best = peaks.first().map(|p| p.1).unwrap_or(0.0);
        let mut picked: Vec<f32> = Vec::new();
        for (alpha, score) in peaks {
            if score < best * 0.6 || picked.len() == 3 {
                break;
            }
            if picked.iter().all(|p| (p - alpha).abs() > 0.6) {
                picked.push(alpha);
            }
        }
        // A line tilted clockwise by α is levelled by an angle of −α.
        picked.into_iter().map(|alpha| -alpha).collect()
    }

    /// The perspective correction that makes the vertical edges (or, with
    /// `horizontal`, the horizontal ones) most nearly parallel, as a value
    /// for [`Crop::vertical`] (or [`Crop::horizontal`]).
    pub fn keystone_suggestion(&self, horizontal: bool) -> Option<f32> {
        let points = if horizontal { &self.horizontal } else { &self.vertical };
        if points.len() < 50 {
            return None;
        }
        let (w, h) = (self.width, self.height);
        let mut best = (f32::MIN, 0.0f32);
        for step in -45..=45 {
            let k = step as f32 / 100.0;
            let crop = if horizontal { Crop { horizontal: k, ..Crop::default() } } else { Crop { vertical: k, ..Crop::default() } };
            let back = crop.homography().inverse();
            let corrected = points.iter().map(|p| {
                let (u, v) = back.map(p.x / w, p.y / h);
                (u * w, v * h)
            });
            let normal = if horizontal { (0.0, 1.0) } else { (1.0, 0.0) };
            let score = Edges::concentration(corrected, normal, w.hypot(h)) * (1.0 - 0.2 * k.abs());
            if score > best.0 {
                best = (score, k);
            }
        }
        Some(best.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A light picture with dark straight lines drawn on it.
    fn lines(width: u32, height: u32, segments: &[((f32, f32), (f32, f32))]) -> RgbImage {
        let mut img = RgbImage::from_pixel(width, height, image::Rgb([220, 220, 220]));
        for &((x0, y0), (x1, y1)) in segments {
            let steps = ((x1 - x0).hypot(y1 - y0) * 2.0) as i32;
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let (x, y) = (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        let (px, py) = (x as i32 + dx, y as i32 + dy);
                        if px >= 0 && py >= 0 && (px as u32) < width && (py as u32) < height {
                            img.put_pixel(px as u32, py as u32, image::Rgb([20, 20, 20]));
                        }
                    }
                }
            }
        }
        img
    }

    #[test]
    fn a_tilted_horizon_is_found() {
        // Lines tilted 3° clockwise.
        let tilt = 3.0f32.to_radians();
        let segments: Vec<_> = [120.0, 200.0, 280.0, 360.0]
            .iter()
            .map(|y| ((40.0, *y), (600.0, y + 560.0 * tilt.tan())))
            .collect();
        let suggestions = Edges::of(&lines(640, 480, &segments)).level_suggestions();
        assert!(!suggestions.is_empty());
        assert!((suggestions[0] + 3.0).abs() < 0.3, "{suggestions:?}");
    }

    #[test]
    fn converging_verticals_are_straightened() {
        // Vertical lines in the corrected picture, drawn where they fall
        // on a photo that needs a vertical correction of 0.2.
        let crop = Crop { vertical: 0.2, ..Crop::default() };
        let h = crop.homography();
        let (w, ht) = (480.0, 640.0);
        let segments: Vec<_> = [0.15, 0.3, 0.5, 0.7, 0.85]
            .iter()
            .map(|u| {
                let (x0, y0) = h.map(*u, 0.05);
                let (x1, y1) = h.map(*u, 0.95);
                ((x0 * w, y0 * ht), (x1 * w, y1 * ht))
            })
            .collect();
        let found = Edges::of(&lines(480, 640, &segments)).keystone_suggestion(false).unwrap();
        assert!((found - 0.2).abs() < 0.04, "{found}");
    }

    #[test]
    fn a_plain_picture_suggests_nothing() {
        let plain = RgbImage::from_pixel(200, 100, image::Rgb([128, 128, 128]));
        let edges = Edges::of(&plain);
        assert!(edges.level_suggestions().is_empty());
        assert!(edges.keystone_suggestion(false).is_none());
    }
}

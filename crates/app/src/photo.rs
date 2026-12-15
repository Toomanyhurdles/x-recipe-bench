//! What the app keeps about each photo: stars, colour label, reject and
//! export marks, crop and perspective, how it is turned, and its own
//! exposure; and what it reads from each photo for finding and sorting them.
//!
//! The notes are written to an XMP sidecar next to each RAF (see `xmp.rs`),
//! so they come back when the folder is opened again, travel with the
//! photos, and the stars and labels show in other programs. Earlier
//! versions kept them in one file per folder, `X Recipe Bench.json`; that
//! is still read, and its notes move into sidecars. The RAF files are never
//! changed. If the folder cannot be written to, the notes are kept in the
//! app's settings instead.

use crate::orientation::Orientation;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const FOLDER_FILE: &str = "X Recipe Bench.json";

/// A crop of the upright photo (after turning): a rectangle, in fractions
/// of the photo's width and height, on the photo tilted by `angle` degrees
/// about its centre (to level a horizon).
///
/// Before tilting, converging lines can be straightened (`vertical`,
/// `horizontal`): the photo is stretched so that a narrower part of it
/// fills the frame's whole width (or height). Positive `vertical` takes in
/// the top edge, for buildings that lean in at the top; negative takes in
/// the bottom. Positive `horizontal` takes in the right edge. Both are
/// fractions of the side, from -0.5 to 0.5. The stretch never leaves the
/// photo, so the corrected picture has no empty corners.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Crop {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    #[serde(default)]
    pub angle: f32,
    #[serde(default)]
    pub vertical: f32,
    #[serde(default)]
    pub horizontal: f32,
}

impl Default for Crop {
    fn default() -> Self {
        Crop { x: 0.0, y: 0.0, w: 1.0, h: 1.0, angle: 0.0, vertical: 0.0, horizontal: 0.0 }
    }
}

/// The most the perspective can be corrected, either way.
pub const MAX_KEYSTONE: f32 = 0.5;

/// A projective map of the unit square onto a four-sided shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Homography([f32; 8]);

impl Homography {
    pub const IDENTITY: Homography = Homography([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);

    /// The map taking the unit square's corners (top left, top right,
    /// bottom right, bottom left) to `quad`'s.
    pub fn square_to(quad: [(f32, f32); 4]) -> Homography {
        let [(x0, y0), (x1, y1), (x2, y2), (x3, y3)] = quad;
        let (dx1, dx2, dx3) = (x1 - x2, x3 - x2, x0 - x1 + x2 - x3);
        let (dy1, dy2, dy3) = (y1 - y2, y3 - y2, y0 - y1 + y2 - y3);
        if dx3.abs() < 1e-9 && dy3.abs() < 1e-9 {
            return Homography([x1 - x0, x3 - x0, x0, y1 - y0, y3 - y0, y0, 0.0, 0.0]);
        }
        let det = dx1 * dy2 - dx2 * dy1;
        let g = (dx3 * dy2 - dx2 * dy3) / det;
        let h = (dx1 * dy3 - dx3 * dy1) / det;
        Homography([x1 - x0 + g * x1, x3 - x0 + h * x3, x0, y1 - y0 + g * y1, y3 - y0 + h * y3, y0, g, h])
    }

    pub fn map(&self, u: f32, v: f32) -> (f32, f32) {
        let [a, b, c, d, e, f, g, h] = self.0;
        let w = g * u + h * v + 1.0;
        ((a * u + b * v + c) / w, (d * u + e * v + f) / w)
    }

    /// The reverse map, as a 3×3 matrix inverse.
    pub fn inverse(&self) -> Homography {
        let [a, b, c, d, e, f, g, h] = self.0;
        let m = [[a, b, c], [d, e, f], [g, h, 1.0]];
        let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
        let inv = |r: usize, c: usize| {
            let (r1, r2) = ((r + 1) % 3, (r + 2) % 3);
            let (c1, c2) = ((c + 1) % 3, (c + 2) % 3);
            (m[c1][r1] * m[c2][r2] - m[c1][r2] * m[c2][r1]) / det
        };
        let k = inv(2, 2);
        Homography([
            inv(0, 0) / k,
            inv(0, 1) / k,
            inv(0, 2) / k,
            inv(1, 0) / k,
            inv(1, 1) / k,
            inv(1, 2) / k,
            inv(2, 0) / k,
            inv(2, 1) / k,
        ])
    }
}

/// The most the photo can be tilted, in degrees either way.
pub const MAX_TILT: f32 = 15.0;

impl Crop {
    /// True if this leaves the photo as it is.
    pub fn is_none(&self) -> bool {
        self.angle.abs() < 0.005
            && !self.has_perspective()
            && self.x <= 0.0005
            && self.y <= 0.0005
            && self.w >= 0.999
            && self.h >= 0.999
    }

    /// True if converging lines are being straightened.
    pub fn has_perspective(&self) -> bool {
        self.vertical.abs() >= 0.001 || self.horizontal.abs() >= 0.001
    }

    /// The map from the corrected picture to the photo (see the type's notes).
    pub fn homography(&self) -> Homography {
        if !self.has_perspective() {
            return Homography::IDENTITY;
        }
        let (v, h) = (self.vertical.clamp(-MAX_KEYSTONE, MAX_KEYSTONE), self.horizontal.clamp(-MAX_KEYSTONE, MAX_KEYSTONE));
        let (top, bottom) = ((v.max(0.0)) / 2.0, (-v).max(0.0) / 2.0);
        let (right, left) = ((h.max(0.0)) / 2.0, (-h).max(0.0) / 2.0);
        Homography::square_to([
            (top, left),
            (1.0 - top, right),
            (1.0 - bottom, 1.0 - right),
            (bottom, 1.0 - left),
        ])
    }

    /// Where a point of the crop's frame falls on the corrected picture,
    /// before tilting, in fractions of width and height. `aspect` is the
    /// photo's width divided by its height (tilting happens in pixels).
    pub fn untilted(&self, u: f32, v: f32, aspect: f32) -> (f32, f32) {
        let (px, py) = ((u - 0.5) * aspect, v - 0.5);
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let (sx, sy) = (cos * px + sin * py, -sin * px + cos * py);
        (sx / aspect + 0.5, sy + 0.5)
    }

    /// Where a point of the crop's frame falls on the photo as stored
    /// (upright), after tilt and perspective.
    pub fn source(&self, u: f32, v: f32, aspect: f32) -> (f32, f32) {
        let (x, y) = self.untilted(u, v, aspect);
        self.homography().map(x, y)
    }

    /// The crop's four corners on the photo: top left, top right, bottom
    /// right, bottom left.
    #[cfg(test)]
    pub fn corners(&self, aspect: f32) -> [(f32, f32); 4] {
        let (x0, y0, x1, y1) = (self.x, self.y, self.x + self.w, self.y + self.h);
        [self.source(x0, y0, aspect), self.source(x1, y0, aspect), self.source(x1, y1, aspect), self.source(x0, y1, aspect)]
    }

    /// True if the whole crop lies on the corrected picture (a tilt cuts the corners off).
    pub fn fits(&self, aspect: f32) -> bool {
        let (x0, y0, x1, y1) = (self.x, self.y, self.x + self.w, self.y + self.h);
        let corners = [self.untilted(x0, y0, aspect), self.untilted(x1, y0, aspect), self.untilted(x1, y1, aspect), self.untilted(x0, y1, aspect)];
        self.w > 0.0 && self.h > 0.0 && corners.iter().all(|(u, v)| (-0.0005..=1.0005).contains(u) && (-0.0005..=1.0005).contains(v))
    }

    /// The same crop made smaller about its centre until it lies on the photo.
    pub fn fitted(mut self, aspect: f32) -> Crop {
        if self.fits(aspect) {
            return self;
        }
        let (cx, cy) = (self.x + self.w / 2.0, self.y + self.h / 2.0);
        let centre = self.untilted(cx, cy, aspect);
        // A centre that has left the photo cannot be shrunk onto it.
        let (cx, cy) = if (0.0..=1.0).contains(&centre.0) && (0.0..=1.0).contains(&centre.1) { (cx, cy) } else { (0.5, 0.5) };
        let (w, h) = (self.w, self.h);
        let scaled = |k: f32| Crop { x: cx - w * k / 2.0, y: cy - h * k / 2.0, w: w * k, h: h * k, ..self };
        let (mut low, mut high) = (0.0f32, 1.0f32);
        for _ in 0..24 {
            let mid = (low + high) / 2.0;
            if scaled(mid).fits(aspect) {
                low = mid;
            } else {
                high = mid;
            }
        }
        self = scaled(low.max(0.02));
        self
    }

    /// The largest centred crop of this shape (width ÷ height, in pixels)
    /// that lies on the photo at this tilt.
    #[cfg(test)]
    pub fn largest(ratio: f32, angle: f32, aspect: f32) -> Crop {
        Crop { angle, ..Crop::default() }.largest_like(ratio, aspect)
    }

    /// As [`largest`](Self::largest), keeping this crop's tilt and perspective.
    pub fn largest_like(&self, ratio: f32, aspect: f32) -> Crop {
        // As fractions: w·aspect ÷ h = ratio.
        let (w, h) = if ratio >= aspect { (1.0, aspect / ratio) } else { (ratio / aspect, 1.0) };
        Crop { x: (1.0 - w) / 2.0, y: (1.0 - h) / 2.0, w, h, ..*self }.fitted(aspect)
    }

    /// Width ÷ height of the cropped picture, in pixels.
    pub fn ratio(&self, aspect: f32) -> f32 {
        self.w * aspect / self.h
    }

    /// The cropped picture. Without a tilt or perspective the pixels are
    /// copied as they are; otherwise each pixel is worked out from its four
    /// neighbours. Works for 8- and 16-bit pictures alike.
    pub fn apply<P>(&self, image: image::ImageBuffer<P, Vec<P::Subpixel>>) -> image::ImageBuffer<P, Vec<P::Subpixel>>
    where
        P: image::Pixel + 'static,
        P::Subpixel: Into<f32> + num_from_f32::FromF32,
    {
        if self.is_none() {
            return image;
        }
        let (iw, ih) = (image.width() as f32, image.height() as f32);
        let aspect = iw / ih;
        let crop = self.fitted(aspect);
        let (ow, oh) = (((crop.w * iw).round() as u32).max(1), ((crop.h * ih).round() as u32).max(1));
        if crop.angle.abs() < 0.005 && !crop.has_perspective() {
            let (x, y) = ((crop.x * iw).round() as u32, (crop.y * ih).round() as u32);
            let (x, y) = (x.min(image.width() - 1), y.min(image.height() - 1));
            return image::imageops::crop_imm(&image, x, y, ow.min(image.width() - x), oh.min(image.height() - y)).to_image();
        }
        let channels = P::CHANNEL_COUNT as usize;
        let (sw, sh) = (image.width(), image.height());
        let source = image.as_raw();
        let mut out = image::ImageBuffer::<P, Vec<P::Subpixel>>::new(ow, oh);
        let homography = crop.homography();
        for oy in 0..oh {
            for ox in 0..ow {
                let (u, v) = (crop.x + (ox as f32 + 0.5) / iw, crop.y + (oy as f32 + 0.5) / ih);
                let (tu, tv) = crop.untilted(u, v, aspect);
                let (su, sv) = homography.map(tu, tv);
                // Position among the source pixels' centres.
                let (fx, fy) = ((su * iw - 0.5).clamp(0.0, iw - 1.0), (sv * ih - 0.5).clamp(0.0, ih - 1.0));
                let (x0, y0) = (fx.floor() as u32, fy.floor() as u32);
                let (x1, y1) = ((x0 + 1).min(sw - 1), (y0 + 1).min(sh - 1));
                let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
                let at = |x: u32, y: u32, c: usize| -> f32 { source[(y as usize * sw as usize + x as usize) * channels + c].into() };
                let pixel = out.get_pixel_mut(ox, oy).channels_mut();
                for c in 0..channels {
                    let top = at(x0, y0, c) * (1.0 - tx) + at(x1, y0, c) * tx;
                    let bottom = at(x0, y1, c) * (1.0 - tx) + at(x1, y1, c) * tx;
                    pixel[c] = num_from_f32::FromF32::from_f32(top * (1.0 - ty) + bottom * ty);
                }
            }
        }
        out
    }
}

/// Turning a worked-out value back into an 8- or 16-bit sample.
pub mod num_from_f32 {
    pub trait FromF32 {
        fn from_f32(v: f32) -> Self;
    }
    impl FromF32 for u8 {
        fn from_f32(v: f32) -> u8 {
            v.round().clamp(0.0, 255.0) as u8
        }
    }
    impl FromF32 for u16 {
        fn from_f32(v: f32) -> u16 {
            v.round().clamp(0.0, 65535.0) as u16
        }
    }
}

/// The five colour labels, named as Lightroom and darktable name them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Label {
    Red,
    Yellow,
    Green,
    Blue,
    Purple,
}

impl Label {
    pub const ALL: [Label; 5] = [Label::Red, Label::Yellow, Label::Green, Label::Blue, Label::Purple];
    pub fn name(self) -> &'static str {
        match self {
            Label::Red => "Red",
            Label::Yellow => "Yellow",
            Label::Green => "Green",
            Label::Blue => "Blue",
            Label::Purple => "Purple",
        }
    }
    pub fn from_name(name: &str) -> Option<Label> {
        Label::ALL.into_iter().find(|l| l.name().eq_ignore_ascii_case(name.trim()))
    }
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Label::Red => [220, 60, 60],
            Label::Yellow => [230, 190, 40],
            Label::Green => [70, 170, 80],
            Label::Blue => [60, 120, 220],
            Label::Purple => [150, 80, 200],
        }
    }
}

/// The app's notes on one photo.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PhotoNote {
    /// 0 for none, otherwise 1 to 5.
    #[serde(skip_serializing_if = "is_zero")]
    pub stars: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crop: Option<Crop>,
    #[serde(skip_serializing_if = "is_upright")]
    pub orientation: Orientation,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<Label>,
    #[serde(skip_serializing_if = "is_false")]
    pub rejected: bool,
    /// Marked to be included in "Export the marked photos".
    #[serde(skip_serializing_if = "is_false")]
    pub export_mark: bool,
    /// This photo's own exposure change, in thirds of a stop, on top of any
    /// recipe's (so one recipe suits a folder while each frame keeps its
    /// own brightness).
    #[serde(skip_serializing_if = "is_zero_i32")]
    pub exposure_thirds: i32,
}

fn is_zero(stars: &u8) -> bool {
    *stars == 0
}

fn is_zero_i32(v: &i32) -> bool {
    *v == 0
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn is_upright(orientation: &Orientation) -> bool {
    orientation.is_identity()
}

impl PhotoNote {
    pub fn is_empty(&self) -> bool {
        self.stars == 0
            && self.crop.is_none_or(|c| c.is_none())
            && self.orientation.is_identity()
            && self.label.is_none()
            && !self.rejected
            && !self.export_mark
            && self.exposure_thirds == 0
    }
}

/// The contents of a folder's `X Recipe Bench.json`: notes by file name.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FolderNotes {
    #[serde(default)]
    pub photos: HashMap<String, PhotoNote>,
}

impl FolderNotes {
    pub fn load(folder: &Path) -> FolderNotes {
        std::fs::read_to_string(folder.join(FOLDER_FILE))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Writes the file. Photos with nothing noted are left out, and a
    /// folder with no notes at all gets no file. (The app now writes
    /// sidecars; this is kept for the tests of reading older folders.)
    #[cfg(test)]
    pub fn save(&self, folder: &Path) -> Result<(), String> {
        let path = folder.join(FOLDER_FILE);
        let kept: std::collections::BTreeMap<&String, &PhotoNote> = self.photos.iter().filter(|(_, n)| !n.is_empty()).collect();
        if kept.is_empty() {
            return match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Could not remove {}: {e}", path.display())),
                _ => Ok(()),
            };
        }
        let text = serde_json::to_string_pretty(&serde_json::json!({ "photos": kept })).map_err(|e| e.to_string())?;
        craft_atomic::atomic_write(&path, text.as_bytes())
            .map_err(|e| format!("Could not write {}: {e}", path.display()))
    }
}

/// What is read from a photo for the Browse tab's filters and sorting.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    pub model: String,
    pub lens: String,
    pub f_number: Option<f64>,
    /// Shutter time in seconds.
    pub shutter: Option<f64>,
    pub shutter_label: String,
    pub iso: Option<u32>,
    pub focal_length: Option<f64>,
    pub date: String,
    /// The camera's count of shutter actuations when the photo was taken.
    pub shutter_count: Option<u32>,
}

/// Fujifilm's maker-note tag for the image count.
const IMAGE_COUNT_TAG: u16 = 0x1438;

impl Facts {
    pub fn from_exif(exif: &xrp_camera::exif::Exif) -> Facts {
        let shutter = exif.exposure_time;
        let shutter_label = shutter.map(xrp_camera::exif::shutter_label).unwrap_or_default();
        Facts {
            model: exif.model.clone(),
            lens: exif.lens.clone(),
            f_number: exif.f_number,
            shutter,
            shutter_label,
            iso: exif.iso,
            focal_length: exif.focal_length,
            date: exif.date_time.clone().unwrap_or_default(),
            shutter_count: exif.fuji.get(&IMAGE_COUNT_TAG).and_then(|v| v.first()).filter(|v| **v > 0).map(|v| *v as u32),
        }
    }

    pub fn focal_label(&self) -> String {
        self.focal_length.map(|f| format!("{} mm", f.round())).unwrap_or_default()
    }

    pub fn aperture_label(&self) -> String {
        self.f_number.map(|f| format!("f/{}", (f * 10.0).round() / 10.0)).unwrap_or_default()
    }
}

/// What the thumbnails are ordered by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortBy {
    #[default]
    Name,
    Date,
    Stars,
    Lens,
    Aperture,
    Shutter,
    Iso,
}

impl SortBy {
    pub const ALL: [SortBy; 7] =
        [SortBy::Name, SortBy::Date, SortBy::Stars, SortBy::Lens, SortBy::Aperture, SortBy::Shutter, SortBy::Iso];
    pub fn label(self) -> &'static str {
        match self {
            SortBy::Name => "Name",
            SortBy::Date => "Date taken",
            SortBy::Stars => "Stars",
            SortBy::Lens => "Lens",
            SortBy::Aperture => "Aperture",
            SortBy::Shutter => "Shutter speed",
            SortBy::Iso => "ISO",
        }
    }
}

/// Which photos the Browse tab shows, and in what order. `None` means "any".
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filter {
    /// Show only photos with exactly this many stars; `Some(0)` is the
    /// photos with none.
    pub stars: Option<u8>,
    pub lens: Option<String>,
    pub aperture: Option<String>,
    pub shutter: Option<String>,
    pub iso: Option<u32>,
    pub camera: Option<String>,
    pub focal: Option<String>,
    pub label: Option<Label>,
    pub rejects: Rejects,
    /// Only photos marked for export.
    pub export_marked: bool,
    pub sort: SortBy,
    pub descending: bool,
}

/// What the filter does with rejected photos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Rejects {
    #[default]
    Show,
    Hide,
    Only,
}

impl Filter {
    /// True if any photo could be hidden.
    pub fn is_filtering(&self) -> bool {
        self.stars.is_some()
            || self.lens.is_some()
            || self.aperture.is_some()
            || self.shutter.is_some()
            || self.iso.is_some()
            || self.camera.is_some()
            || self.focal.is_some()
            || self.label.is_some()
            || self.rejects != Rejects::Show
            || self.export_marked
    }

    pub fn clear(&mut self) {
        *self = Filter { sort: self.sort, descending: self.descending, ..Default::default() };
    }

    /// True if a photo with these stars and facts is shown. A photo whose
    /// facts have not been read yet passes only if no fact is asked for.
    pub fn shows(&self, note: &PhotoNote, facts: Option<&Facts>) -> bool {
        if self.stars.is_some_and(|wanted| note.stars != wanted) {
            return false;
        }
        if self.label.is_some() && note.label != self.label {
            return false;
        }
        if self.export_marked && !note.export_mark {
            return false;
        }
        match self.rejects {
            Rejects::Hide if note.rejected => return false,
            Rejects::Only if !note.rejected => return false,
            _ => {}
        }
        let needs_facts = self.lens.is_some()
            || self.aperture.is_some()
            || self.shutter.is_some()
            || self.iso.is_some()
            || self.camera.is_some()
            || self.focal.is_some();
        let Some(facts) = facts else { return !needs_facts };
        self.camera.as_ref().is_none_or(|c| &facts.model == c)
            && self.focal.as_ref().is_none_or(|f| &facts.focal_label() == f)
            && self.lens.as_ref().is_none_or(|l| &facts.lens == l)
            && self.aperture.as_ref().is_none_or(|a| &facts.aperture_label() == a)
            && self.shutter.as_ref().is_none_or(|s| &facts.shutter_label == s)
            && self.iso.is_none_or(|i| facts.iso == Some(i))
    }

    /// The photos to show, in order.
    pub fn apply(&self, files: &[PathBuf], note: impl Fn(&Path) -> PhotoNote, facts: &HashMap<PathBuf, Facts>) -> Vec<PathBuf> {
        let stars = |f: &Path| note(f).stars;
        let mut shown: Vec<&PathBuf> = files.iter().filter(|f| self.shows(&note(f), facts.get(*f))).collect();
        let number = |v: Option<f64>| v.unwrap_or(f64::MAX);
        let fact = |f: &PathBuf| facts.get(f);
        match self.sort {
            SortBy::Name => {}
            SortBy::Date => shown.sort_by_key(|f| fact(f).map(|x| x.date.clone()).unwrap_or_default()),
            SortBy::Stars => shown.sort_by_key(|f| stars(f)),
            SortBy::Lens => shown.sort_by_key(|f| fact(f).map(|x| x.lens.clone()).unwrap_or_default()),
            SortBy::Aperture => shown.sort_by(|a, b| {
                number(fact(a).and_then(|x| x.f_number)).total_cmp(&number(fact(b).and_then(|x| x.f_number)))
            }),
            SortBy::Shutter => shown.sort_by(|a, b| {
                number(fact(a).and_then(|x| x.shutter)).total_cmp(&number(fact(b).and_then(|x| x.shutter)))
            }),
            SortBy::Iso => shown.sort_by_key(|f| fact(f).and_then(|x| x.iso).unwrap_or(u32::MAX)),
        }
        if self.descending {
            shown.reverse();
        }
        shown.into_iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_crop_copies_the_pixels_and_a_tilt_stays_on_the_photo() {
        let mut photo = image::RgbImage::new(200, 100);
        for (x, _, p) in photo.enumerate_pixels_mut() {
            *p = image::Rgb([x as u8, 0, 0]);
        }
        let right_half = Crop { x: 0.5, y: 0.0, w: 0.5, h: 1.0, ..Default::default() };
        let out = right_half.apply(photo.clone());
        assert_eq!((out.width(), out.height()), (100, 100));
        assert_eq!(out.get_pixel(0, 0)[0], 100);
        assert!(Crop::default().is_none());
        assert_eq!(Crop::default().apply(photo.clone()), photo);

        // Tilted 10°: the full frame no longer fits; the largest 2:1 crop does.
        let full = Crop { angle: 10.0, ..Default::default() };
        assert!(!full.fits(2.0));
        let largest = Crop::largest(2.0, 10.0, 2.0);
        assert!(largest.fits(2.0) && largest.w < 0.9 && largest.w > 0.5);
        assert!((largest.ratio(2.0) - 2.0).abs() < 0.01);
        let out = largest.apply(photo);
        assert!((out.width() as f32 / out.height() as f32 - 2.0).abs() < 0.05);
        // A square from a 2:1 photo, untilted, is the full height.
        let square = Crop::largest(1.0, 0.0, 2.0);
        assert!((square.h - 1.0).abs() < 0.001 && (square.w - 0.5).abs() < 0.001);
    }

    #[test]
    fn notes_are_written_to_the_folder_and_read_back() {
        let dir = std::env::temp_dir().join(format!("xrb-notes-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut notes = FolderNotes::default();
        notes.photos.insert(
            "DSCF0001.RAF".into(),
            PhotoNote {
                stars: 4,
                crop: Some(Crop { x: 0.1, y: 0.2, w: 0.5, h: 0.5, angle: -2.5, ..Default::default() }),
                orientation: Orientation::default().rotated_cw(),
                ..Default::default()
            },
        );
        notes.photos.insert("DSCF0002.RAF".into(), PhotoNote::default());
        notes.save(&dir).unwrap();
        let back = FolderNotes::load(&dir);
        assert_eq!(back.photos.len(), 1, "photos with nothing noted are not listed");
        assert_eq!(back.photos["DSCF0001.RAF"], notes.photos["DSCF0001.RAF"]);
        // Nothing left to note: the file goes away.
        FolderNotes::default().save(&dir).unwrap();
        assert!(!dir.join(FOLDER_FILE).exists());
        assert_eq!(FolderNotes::load(&dir), FolderNotes::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn perspective_maps_the_frame_inside_the_photo_and_back() {
        let crop = Crop { vertical: 0.3, horizontal: -0.1, ..Default::default() };
        let h = crop.homography();
        // The top corners come in; the corrected picture never leaves the photo.
        let (x, y) = h.map(0.0, 0.0);
        assert!((x - 0.15).abs() < 1e-4 && (y - 0.05).abs() < 1e-4, "{x} {y}");
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.5, 0.5)] {
            let (x, y) = h.map(u, v);
            assert!((-1e-4..=1.0001).contains(&x) && (-1e-4..=1.0001).contains(&y), "{u} {v} → {x} {y}");
            let (bu, bv) = h.inverse().map(x, y);
            assert!((bu - u).abs() < 1e-3 && (bv - v).abs() < 1e-3);
        }
        assert!(!crop.is_none());
        // Applied to a picture, the result keeps the frame's size.
        let photo = image::RgbImage::from_pixel(40, 30, image::Rgb([9, 9, 9]));
        let out = Crop { vertical: 0.2, ..Default::default() }.apply(photo);
        assert_eq!(out.dimensions(), (40, 30));
    }

    #[test]
    fn photos_are_filtered_and_sorted() {
        let files: Vec<PathBuf> = ["a.RAF", "b.RAF", "c.RAF", "d.RAF"].iter().map(PathBuf::from).collect();
        let fact = |lens: &str, f: f64, shutter: (u32, u32), iso: u32| {
            Facts::from_exif(&xrp_camera::exif::Exif {
                lens: lens.into(),
                f_number: Some(f),
                exposure_time: Some(shutter.0 as f64 / shutter.1 as f64),
                iso: Some(iso),
                ..Default::default()
            })
        };
        let mut facts = HashMap::new();
        facts.insert(files[0].clone(), fact("XF23mm", 2.8, (1, 250), 640));
        facts.insert(files[1].clone(), fact("XF35mm", 1.4, (1, 60), 3200));
        facts.insert(files[2].clone(), fact("XF23mm", 8.0, (2, 1), 160));
        // d.RAF has not been read yet.
        let stars = |p: &Path| match p.to_str().unwrap() {
            "a.RAF" => PhotoNote { stars: 3, label: Some(Label::Red), ..Default::default() },
            "b.RAF" => PhotoNote { stars: 5, rejected: true, ..Default::default() },
            "c.RAF" => PhotoNote { export_mark: true, ..Default::default() },
            _ => PhotoNote::default(),
        };
        let names = |list: Vec<PathBuf>| list.iter().map(|p| p.to_str().unwrap()[..1].to_string()).collect::<String>();

        let mut filter = Filter::default();
        assert_eq!(names(filter.apply(&files, stars, &facts)), "abcd");
        filter.stars = Some(3);
        assert_eq!(names(filter.apply(&files, stars, &facts)), "a", "exactly three, not three and up");
        filter.stars = Some(5);
        assert_eq!(names(filter.apply(&files, stars, &facts)), "b");
        filter.stars = Some(0);
        assert_eq!(names(filter.apply(&files, stars, &facts)), "cd", "photos with no stars");
        filter.clear();
        filter.lens = Some("XF23mm".into());
        assert_eq!(names(filter.apply(&files, stars, &facts)), "ac");
        filter.aperture = Some("f/8".into());
        assert_eq!(names(filter.apply(&files, stars, &facts)), "c");
        filter.clear();
        filter.shutter = Some("1/60 s".into());
        assert_eq!(names(filter.apply(&files, stars, &facts)), "b");

        filter.clear();
        filter.sort = SortBy::Aperture;
        assert_eq!(names(filter.apply(&files, stars, &facts)), "bacd");
        filter.sort = SortBy::Shutter;
        assert_eq!(names(filter.apply(&files, stars, &facts)), "abcd");
        filter.sort = SortBy::Iso;
        filter.descending = true;
        assert_eq!(names(filter.apply(&files, stars, &facts)), "dbac");
        assert_eq!(facts[&files[2]].shutter_label, "2 s");

        // Marks.
        let mut filter = Filter::default();
        filter.label = Some(Label::Red);
        assert_eq!(names(filter.apply(&files, stars, &facts)), "a");
        filter.clear();
        filter.rejects = Rejects::Hide;
        assert_eq!(names(filter.apply(&files, stars, &facts)), "acd");
        filter.rejects = Rejects::Only;
        assert_eq!(names(filter.apply(&files, stars, &facts)), "b");
        filter.clear();
        filter.export_marked = true;
        assert_eq!(names(filter.apply(&files, stars, &facts)), "c");
    }
}

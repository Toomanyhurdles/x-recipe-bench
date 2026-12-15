//! How exports are finished and named: file format, resize, quality,
//! details written into the file, file names.
//!
//! The camera makes the picture: a JPEG, an 8- or 16-bit TIFF, or (on
//! X-Processor 5 bodies) a 10-bit HEIF. JPEG XL is made by the app from the
//! camera's JPEG (8-bit) or 16-bit TIFF, with craft-jxl. The app only
//! changes the camera's file when asked to turn it, crop it, add a border,
//! resize it or write details into it; otherwise it is saved untouched.
//! `Finish` gathers everything that is done to one export.

use crate::border::Border;
use crate::orientation::Orientation;
use image::DynamicImage;
use serde::{Deserialize, Serialize};
use xrp_camera::Error;

/// The kinds of file an export can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ExportFormat {
    #[default]
    Jpeg,
    Tiff8,
    Tiff16,
    /// 10-bit HEIF, made by X-Processor 5 bodies.
    Heif,
    /// JPEG XL from the camera's JPEG.
    Jxl8,
    /// JPEG XL from the camera's 16-bit TIFF.
    Jxl16,
}

impl ExportFormat {
    pub const ALL: [ExportFormat; 6] =
        [ExportFormat::Jpeg, ExportFormat::Tiff8, ExportFormat::Tiff16, ExportFormat::Heif, ExportFormat::Jxl8, ExportFormat::Jxl16];

    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::Jpeg => "JPEG",
            ExportFormat::Tiff8 => "TIFF 8-bit",
            ExportFormat::Tiff16 => "TIFF 16-bit",
            ExportFormat::Heif => "HEIF 10-bit",
            ExportFormat::Jxl8 => "JPEG XL 8-bit",
            ExportFormat::Jxl16 => "JPEG XL 16-bit",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Jpeg => "jpg",
            ExportFormat::Tiff8 | ExportFormat::Tiff16 => "tif",
            ExportFormat::Heif => "heif",
            ExportFormat::Jxl8 | ExportFormat::Jxl16 => "jxl",
        }
    }

    /// What the camera is asked to make (profile file-type code).
    pub fn camera_output(self) -> i32 {
        use xrp_camera::profile::output;
        match self {
            ExportFormat::Jpeg | ExportFormat::Jxl8 => output::JPEG,
            ExportFormat::Tiff8 => output::TIFF_8,
            ExportFormat::Tiff16 | ExportFormat::Jxl16 => output::TIFF_16,
            ExportFormat::Heif => output::HEIF,
        }
    }

    /// Whether a body can make this; unknown bodies are offered only what
    /// every body can (JPEG, and JPEG XL made from it).
    pub fn available_on(self, model: Option<&str>) -> bool {
        let body = model.and_then(xrp_recipes::bodies::find);
        match self {
            ExportFormat::Jpeg | ExportFormat::Jxl8 => true,
            ExportFormat::Tiff8 => body.is_some_and(|b| b.tiff_8),
            ExportFormat::Tiff16 | ExportFormat::Jxl16 => body.is_some_and(|b| b.tiff_16),
            ExportFormat::Heif => body.is_some_and(|b| b.heif),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportOptions {
    /// JPEG (and JPEG XL) quality used when the app has to save the picture
    /// again (turned, bordered or resized). 1–100.
    pub quality: u8,
    /// Make the picture smaller so its longer side is `long_edge` pixels.
    pub resize: bool,
    pub long_edge: u32,
    /// File name pattern. `{photo}` is the RAF's name without ".RAF",
    /// `{recipe}` the recipe's name.
    pub naming: String,
    pub format: ExportFormat,
    /// Written into exported files when not empty.
    pub artist: String,
    pub copyright: String,
    /// Write the recipe's name and the photo's stars and label into the file.
    pub describe: bool,
}

pub const DEFAULT_NAMING: &str = "{photo} - {recipe}";

impl Default for ExportOptions {
    fn default() -> Self {
        ExportOptions {
            quality: 98,
            resize: false,
            long_edge: 3000,
            naming: DEFAULT_NAMING.into(),
            format: ExportFormat::Jpeg,
            artist: String::new(),
            copyright: String::new(),
            describe: false,
        }
    }
}

impl ExportOptions {
    /// The file name (with the format's extension) for a photo exported
    /// with a recipe, or with none (`recipe` = `None`), in which case the
    /// recipe part of the pattern and the separator next to it are dropped.
    pub fn file_name(&self, photo: &str, recipe: Option<&str>) -> String {
        let pattern = if self.naming.contains("{photo}") { self.naming.as_str() } else { DEFAULT_NAMING };
        let name = match recipe {
            Some(recipe) => pattern.replace("{recipe}", recipe),
            None => pattern
                .split("{recipe}")
                .map(|part| part.trim_matches([' ', '-', '_', ',', '(', ')']))
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" "),
        };
        let name = name.replace("{photo}", photo);
        let safe: String =
            name.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
        format!("{}.{}", safe.trim_matches(['.', ' ']), self.format.extension())
    }
}

/// Details written into an exported file (as XMP).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Meta {
    pub artist: String,
    pub copyright: String,
    pub recipe: Option<String>,
    pub stars: u8,
    pub label: Option<crate::photo::Label>,
}

impl Meta {
    pub fn is_empty(&self) -> bool {
        self.artist.is_empty() && self.copyright.is_empty() && self.recipe.is_none() && self.stars == 0 && self.label.is_none()
    }

    /// The details as an XMP packet.
    pub fn packet(&self) -> String {
        let esc = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
        let mut attributes = String::new();
        if self.stars > 0 {
            attributes.push_str(&format!(" xmp:Rating=\"{}\"", self.stars));
        }
        if let Some(label) = self.label {
            attributes.push_str(&format!(" xmp:Label=\"{}\"", label.name()));
        }
        if let Some(recipe) = &self.recipe {
            attributes.push_str(&format!(" xrb:Recipe=\"{}\"", esc(recipe)));
        }
        let lang_alt = |text: &str| format!("<rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt>", esc(text));
        let mut elements = String::new();
        if !self.artist.is_empty() {
            elements.push_str(&format!("<dc:creator><rdf:Seq><rdf:li>{}</rdf:li></rdf:Seq></dc:creator>", esc(&self.artist)));
        }
        if !self.copyright.is_empty() {
            elements.push_str(&format!("<dc:rights>{}</dc:rights>", lang_alt(&self.copyright)));
        }
        if let Some(recipe) = &self.recipe {
            elements.push_str(&format!("<dc:description>{}</dc:description>", lang_alt(&format!("Recipe: {recipe}"))));
        }
        format!(
            "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?><x:xmpmeta xmlns:x=\"adobe:ns:meta/\" x:xmptk=\"X Recipe Bench\">\
             <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" \
             xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
             xmlns:xrb=\"https://github.com/Toomanyhurdles/X-Recipe-Bench/ns/1.0/\"{attributes}>{elements}</rdf:Description>\
             </rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>"
        )
    }
}

/// Everything done to one exported picture after the camera made it.
#[derive(Debug, Clone, PartialEq)]
pub struct Finish {
    pub orientation: Orientation,
    /// Cut down to this part of the upright photo, after turning.
    pub crop: Option<crate::photo::Crop>,
    pub border: Border,
    pub options: ExportOptions,
    pub meta: Meta,
}

fn failed(what: &str) -> impl Fn(String) -> Error + '_ {
    move |e| Error::Other(format!("{what}: {e}"))
}

impl Finish {
    /// True if the pixels must be changed (turned, cropped, resized, bordered).
    fn changes_pixels(&self) -> bool {
        let crop = self.crop.filter(|c| !c.is_none());
        !(self.orientation.is_identity() && crop.is_none() && self.border.is_none() && !self.options.resize)
    }

    /// The file to save, from what the camera made. Untouched if nothing was
    /// asked for; otherwise the pixels are turned, cropped, resized, given
    /// the border (in that order) and saved again, keeping the camera's
    /// details (EXIF) where the format allows.
    #[cfg(test)]
    pub fn apply(&self, camera: Vec<u8>) -> Result<Vec<u8>, Error> {
        self.apply_noting(camera).map(|(bytes, _)| bytes)
    }

    /// As [`apply`](Self::apply), with notes for the user about anything
    /// that could not be done in this format.
    pub fn apply_noting(&self, camera: Vec<u8>) -> Result<(Vec<u8>, Vec<String>), Error> {
        let mut notes = Vec::new();
        let packet = (!self.meta.is_empty()).then(|| self.meta.packet());
        match self.options.format {
            ExportFormat::Jpeg => {
                let mut bytes = if self.changes_pixels() {
                    let image = self.finish_pixels(crate::jpeg::decode(&camera).map_err(failed("Could not read the developed image"))?, exif_turn(&camera));
                    crate::jpeg::encode(&image.to_rgb8(), self.options.quality, Some(&camera)).map_err(failed("Could not save the finished image"))?
                } else {
                    camera
                };
                if let Some(packet) = &packet {
                    bytes = crate::jpeg::with_segment(&bytes, crate::jpeg::xmp_segment(packet)).map_err(failed("Could not add the details"))?;
                }
                Ok((bytes, notes))
            }
            ExportFormat::Heif => {
                if self.changes_pixels() || packet.is_some() {
                    notes.push("HEIF files are saved as the camera made them: turning, crop, border, resizing and details were not applied.".into());
                }
                Ok((camera, notes))
            }
            ExportFormat::Tiff8 | ExportFormat::Tiff16 => {
                if !self.changes_pixels() {
                    if packet.is_some() {
                        notes.push("Details (artist, recipe, stars) are not written into TIFF files.".into());
                    }
                    return Ok((camera, notes));
                }
                let image = decode_tiff(&camera)?;
                let image = self.finish_pixels(image, Orientation::default());
                notes.push("The TIFF was saved again after turning, cropping or resizing, so the camera's details (EXIF) are not in it.".into());
                Ok((encode_tiff(&image, self.options.format == ExportFormat::Tiff16)?, notes))
            }
            ExportFormat::Jxl8 => {
                let image = crate::jpeg::decode(&camera).map_err(failed("Could not read the developed image"))?;
                let turned = exif_turn(&camera);
                let image = if self.changes_pixels() { self.finish_pixels(image, turned) } else { turned.apply(image) };
                let rgb = image.to_rgb8();
                // The camera's details, marked upright as the pixels now are.
                let exif = xrp_camera::exif::upright_segment(&camera).and_then(|(_, payload)| payload.get(6..).map(<[u8]>::to_vec));
                let metadata = craft_jxl::Metadata { icc: None, exif, xmp: packet.map(|p| p.into_bytes()) };
                let reference = craft_jxl::ImageRef {
                    width: rgb.width(),
                    height: rgb.height(),
                    layout: craft_jxl::Layout::Rgb,
                    samples: craft_jxl::Samples::U8(rgb.as_raw()),
                };
                let options = craft_jxl::EncodeOptions { quality: self.options.quality.clamp(1, 100), ..Default::default() };
                let bytes = craft_jxl::encode(&reference, options, &metadata).map_err(|e| Error::Other(format!("Could not make the JPEG XL file: {e}")))?;
                Ok((bytes, notes))
            }
            ExportFormat::Jxl16 => {
                let image = decode_tiff(&camera)?;
                let image = if self.changes_pixels() { self.finish_pixels(image, Orientation::default()) } else { image };
                let rgb = image.to_rgb16();
                let metadata = craft_jxl::Metadata { icc: None, exif: None, xmp: packet.map(|p| p.into_bytes()) };
                let reference = craft_jxl::ImageRef {
                    width: rgb.width(),
                    height: rgb.height(),
                    layout: craft_jxl::Layout::Rgb,
                    samples: craft_jxl::Samples::U16(rgb.as_raw()),
                };
                let options = craft_jxl::EncodeOptions { quality: self.options.quality.clamp(1, 100), ..Default::default() };
                let bytes = craft_jxl::encode(&reference, options, &metadata).map_err(|e| Error::Other(format!("Could not make the JPEG XL file: {e}")))?;
                Ok((bytes, notes))
            }
        }
    }

    /// Turns (first as the camera recorded, then as the user turned it),
    /// crops, resizes and borders a picture of 8 or 16 bits a channel.
    fn finish_pixels(&self, image: DynamicImage, recorded: Orientation) -> DynamicImage {
        let image = self.orientation.apply(recorded.apply(image));
        let crop = self.crop.filter(|c| !c.is_none());
        let wide = matches!(image, DynamicImage::ImageRgb16(_) | DynamicImage::ImageRgba16(_) | DynamicImage::ImageLuma16(_));
        if wide {
            let mut rgb = image.to_rgb16();
            if let Some(crop) = crop {
                rgb = crop.apply(rgb);
            }
            if let Some((w, h)) = self.resized(rgb.width(), rgb.height()) {
                rgb = image::imageops::resize(&rgb, w, h, image::imageops::FilterType::Lanczos3);
            }
            DynamicImage::ImageRgb16(self.border.add_wide(rgb))
        } else {
            let mut rgb = image.to_rgb8();
            if let Some(crop) = crop {
                rgb = crop.apply(rgb);
            }
            if let Some((w, h)) = self.resized(rgb.width(), rgb.height()) {
                rgb = crate::resize::resize(&rgb, w, h, crate::resize::Quality::Best);
            }
            DynamicImage::ImageRgb8(self.border.add(rgb))
        }
    }

    /// The size to shrink to, if resizing is on and the picture is larger.
    fn resized(&self, w: u32, h: u32) -> Option<(u32, u32)> {
        if !self.options.resize {
            return None;
        }
        let long = self.options.long_edge.clamp(64, 20000);
        // Only ever make it smaller.
        if w.max(h) <= long {
            return None;
        }
        let scale = long as f32 / w.max(h) as f32;
        Some((((w as f32 * scale).round() as u32).max(1), ((h as f32 * scale).round() as u32).max(1)))
    }
}

/// How the camera recorded a JPEG's turn (its pixels are then turned upright).
fn exif_turn(jpeg: &[u8]) -> Orientation {
    Orientation::from_exif(xrp_camera::exif::parse_jpeg(jpeg).map(|e| e.orientation).unwrap_or(1))
}

pub fn decode_tiff(bytes: &[u8]) -> Result<DynamicImage, Error> {
    image::load_from_memory_with_format(bytes, image::ImageFormat::Tiff)
        .map_err(|e| Error::Other(format!("Could not read the camera's TIFF: {e}")))
}

fn encode_tiff(image: &DynamicImage, sixteen: bool) -> Result<Vec<u8>, Error> {
    let mut out = std::io::Cursor::new(Vec::new());
    let picture = if sixteen { DynamicImage::ImageRgb16(image.to_rgb16()) } else { DynamicImage::ImageRgb8(image.to_rgb8()) };
    picture.write_to(&mut out, image::ImageFormat::Tiff).map_err(|e| Error::Other(format!("Could not save the TIFF: {e}")))?;
    Ok(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_follow_the_pattern() {
        let o = ExportOptions::default();
        assert_eq!(o.file_name("DSCF2002", Some("Campfire")), "DSCF2002 - Campfire.jpg");
        assert_eq!(o.file_name("DSCF2002", None), "DSCF2002.jpg");
        let o = ExportOptions { naming: "{recipe}_{photo}".into(), ..Default::default() };
        assert_eq!(o.file_name("DSCF2002", Some("A/B: test")), "A_B_ test_DSCF2002.jpg");
        assert_eq!(o.file_name("DSCF2002", None), "DSCF2002.jpg");
        // A pattern without the photo's name would give every file the same name.
        let o = ExportOptions { naming: "export".into(), ..Default::default() };
        assert_eq!(o.file_name("DSCF2002", Some("Campfire")), "DSCF2002 - Campfire.jpg");
        let o = ExportOptions { format: ExportFormat::Tiff16, ..Default::default() };
        assert_eq!(o.file_name("DSCF2002", None), "DSCF2002.tif");
    }

    #[test]
    fn formats_follow_the_body() {
        assert!(ExportFormat::Tiff16.available_on(Some("X-T4")));
        assert!(!ExportFormat::Heif.available_on(Some("X-T4")));
        assert!(ExportFormat::Heif.available_on(Some("X-M5")));
        assert!(!ExportFormat::Tiff8.available_on(Some("X100V")));
        assert!(ExportFormat::Jxl8.available_on(None) && !ExportFormat::Tiff8.available_on(None));
    }

    #[test]
    fn details_go_into_jpegs_and_jpeg_xl_is_made() {
        let img = image::RgbImage::from_pixel(32, 16, image::Rgb([90, 120, 150]));
        let camera = crate::jpeg::encode(&img, 95, None).unwrap();
        let meta = Meta { artist: "Ben".into(), recipe: Some("Kodak & co".into()), stars: 4, ..Default::default() };
        let finish = Finish { orientation: Orientation::default(), crop: None, border: Border::default(), options: ExportOptions::default(), meta };
        let out = finish.apply(camera.clone()).unwrap();
        let text = String::from_utf8_lossy(&out).to_string();
        assert!(text.contains("xmp:Rating=\"4\"") && text.contains("Kodak &amp; co") && text.contains("<rdf:li>Ben</rdf:li>"));
        assert_eq!(crate::jpeg::decode(&out).unwrap().width(), 32);

        let jxl = Finish { options: ExportOptions { format: ExportFormat::Jxl8, ..Default::default() }, ..finish.clone() };
        let out = jxl.apply(camera).unwrap();
        assert!(out.starts_with(&[0xFF, 0x0A]) || out.starts_with(&[0, 0, 0, 0x0C]), "a JPEG XL file");
    }

    #[test]
    fn sixteen_bit_tiffs_are_cropped_and_kept_sixteen_bit() {
        let img = image::ImageBuffer::<image::Rgb<u16>, Vec<u16>>::from_pixel(40, 20, image::Rgb([1000, 30000, 65000]));
        let tiff = encode_tiff(&DynamicImage::ImageRgb16(img), true).unwrap();
        let crop = crate::photo::Crop { x: 0.0, y: 0.0, w: 0.5, h: 1.0, ..Default::default() };
        let finish = Finish {
            orientation: Orientation::default(),
            crop: Some(crop),
            border: Border::default(),
            options: ExportOptions { format: ExportFormat::Tiff16, ..Default::default() },
            meta: Meta::default(),
        };
        let (out, notes) = finish.apply_noting(tiff).unwrap();
        assert_eq!(notes.len(), 1);
        let back = decode_tiff(&out).unwrap();
        assert_eq!((back.width(), back.height()), (20, 20));
        assert_eq!(back.to_rgb16().get_pixel(5, 5).0, [1000, 30000, 65000]);
    }

    #[test]
    fn resizing_shrinks_to_the_long_edge_and_never_enlarges() {
        let img = image::RgbImage::from_pixel(400, 200, image::Rgb([90, 120, 150]));
        let picture = crate::jpeg::encode(&img, 95, None).unwrap();
        let finish = |long_edge: u32, border: Border| Finish {
            orientation: Orientation::default(),
            crop: None,
            border,
            options: ExportOptions { resize: true, long_edge, ..Default::default() },
            meta: Meta::default(),
        };
        let size = |bytes: Vec<u8>| {
            let i = crate::jpeg::decode(&bytes).unwrap();
            (i.width(), i.height())
        };
        assert_eq!(size(finish(100, Border::default()).apply(picture.clone()).unwrap()), (100, 50));
        assert_eq!(size(finish(1000, Border::default()).apply(picture.clone()).unwrap()), (400, 200));
        // The border is measured on the resized picture: 10% of 50 = 5 px a side.
        let bordered = Border { on: true, percent: 10.0, ..Default::default() };
        assert_eq!(size(finish(100, bordered).apply(picture).unwrap()), (110, 60));
    }
}

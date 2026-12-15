//! Reading and writing JPEG pictures.
//!
//! The codec is `craft-jpeg` from craft-libs. These helpers turn its output
//! into the `image` crate's `RgbImage`, which the rest of the app uses for
//! turning, cropping, resizing and borders.

use image::{DynamicImage, RgbImage};

/// A JPEG decoded at full size.
pub fn decode(bytes: &[u8]) -> Result<DynamicImage, String> {
    let decoded = craft_jpeg::decode(bytes, &craft_jpeg::Limits::default(), craft_jpeg::adobe_transform(bytes))
        .map_err(|e| e.to_string())?;
    to_image(decoded)
}

/// A JPEG decoded at a size whose long side is at least `min_side`, using the
/// fast reduced decode (1/2, 1/4 or 1/8) when the picture is big enough.
/// Much quicker than a full decode for thumbnails.
pub fn decode_at_least(bytes: &[u8], min_side: u32) -> Result<DynamicImage, String> {
    let (w, h) = size(bytes).unwrap_or((0, 0));
    let long = w.max(h);
    // The largest shrink (1..=3, i.e. 1/2..1/8) that still leaves `min_side` pixels.
    let shrink = (1..=3u8).rev().find(|s| long >> s >= min_side).unwrap_or(0);
    if shrink == 0 {
        return decode(bytes);
    }
    let decoded = craft_jpeg::decode_reduced(bytes, &craft_jpeg::Limits::default(), craft_jpeg::adobe_transform(bytes), shrink)
        .map_err(|e| e.to_string())?;
    to_image(decoded)
}

/// The picture's width and height, read from its header.
pub fn size(bytes: &[u8]) -> Option<(u32, u32)> {
    let header = craft_metadata::inspect_jpeg(bytes)?;
    Some((header.width, header.height))
}

fn to_image(decoded: craft_jpeg::Decoded) -> Result<DynamicImage, String> {
    let craft_jpeg::Samples::U8(samples) = decoded.samples else {
        return Err("12-bit JPEG pictures are not supported".into());
    };
    let rgb = match decoded.components {
        3 => samples,
        // Grey and CMYK pictures go through RGBA, then the alpha is dropped.
        n => craft_jpeg::to_rgba8(&samples, n)
            .map_err(|_| format!("pictures with {n} colour channels are not supported"))?
            .chunks_exact(4)
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect(),
    };
    RgbImage::from_raw(decoded.width, decoded.height, rgb)
        .map(DynamicImage::ImageRgb8)
        .ok_or_else(|| "the decoded picture has the wrong size".to_string())
}

/// Saves `image` as a JPEG at `quality` (1–100). When `details_from` is the
/// camera's JPEG, its EXIF block goes along, marked upright because the pixels
/// already are.
pub fn encode(image: &RgbImage, quality: u8, details_from: Option<&[u8]>) -> Result<Vec<u8>, String> {
    encode_with(image, quality, details_from, &[])
}

/// As [`encode`], with more APPn segments (marker, payload) after the EXIF.
pub fn encode_with(image: &RgbImage, quality: u8, details_from: Option<&[u8]>, extra: &[(u8, Vec<u8>)]) -> Result<Vec<u8>, String> {
    let mut segments: Vec<(u8, Vec<u8>)> = details_from.and_then(xrp_camera::exif::upright_segment).into_iter().collect();
    segments.extend(extra.iter().cloned());
    craft_jpeg::encode_baseline(
        image.as_raw(),
        image.width() as usize,
        image.height() as usize,
        3,
        quality.clamp(1, 100),
        // The same colour detail as the camera's own JPEGs.
        craft_jpeg::ChromaSubsampling::S422,
        &segments,
    )
    .map_err(|e| e.to_string())
}

/// The APP1 marker, and the name that starts an XMP packet's APP1 segment.
pub const APP1: u8 = 0xE1;
pub const XMP_NAME: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";

/// An XMP packet as an APP1 segment payload.
pub fn xmp_segment(packet: &str) -> (u8, Vec<u8>) {
    let mut payload = XMP_NAME.to_vec();
    payload.extend_from_slice(packet.as_bytes());
    (APP1, payload)
}

/// `jpeg` with one more segment, placed after the APPn segments already at
/// its start (so the EXIF stays first). The pixels are not touched.
pub fn with_segment(jpeg: &[u8], (marker, payload): (u8, Vec<u8>)) -> Result<Vec<u8>, String> {
    if jpeg.len() < 4 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return Err("not a JPEG".into());
    }
    if payload.len() + 2 > 0xFFFF {
        return Err("the details are too long for a JPEG segment".into());
    }
    let mut at = 2;
    while at + 4 <= jpeg.len() && jpeg[at] == 0xFF && (0xE0..=0xEF).contains(&jpeg[at + 1]) {
        let length = u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]) as usize;
        at += 2 + length;
    }
    let at = at.min(jpeg.len());
    let mut out = Vec::with_capacity(jpeg.len() + payload.len() + 4);
    out.extend_from_slice(&jpeg[..at]);
    out.extend_from_slice(&[0xFF, marker]);
    out.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(&payload);
    out.extend_from_slice(&jpeg[at..]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_survives_saving_and_reading() {
        let img = RgbImage::from_fn(64, 32, |x, _| image::Rgb([(x * 4) as u8, 100, 200]));
        let jpeg = encode(&img, 95, None).unwrap();
        assert_eq!(size(&jpeg), Some((64, 32)));
        let back = decode(&jpeg).unwrap().to_rgb8();
        assert_eq!(back.dimensions(), (64, 32));
        let p = back.get_pixel(40, 10);
        assert!((p[0] as i32 - 160).abs() < 12 && (p[2] as i32 - 200).abs() < 12, "{p:?}");
        // A quick small decode for thumbnails: 1/4 still covers 16 pixels.
        assert_eq!(decode_at_least(&jpeg, 16).unwrap().width(), 16);
        assert!(decode(b"not a picture").is_err());
    }

    #[test]
    fn a_segment_is_added_after_the_exif() {
        let camera = xrp_camera::exif::test_jpeg(1, &[]);
        let img = RgbImage::from_pixel(8, 8, image::Rgb([1, 2, 3]));
        let jpeg = encode(&img, 90, Some(&camera)).unwrap();
        let out = with_segment(&jpeg, xmp_segment("<x:xmpmeta/>")).unwrap();
        assert_eq!(xrp_camera::exif::parse_jpeg(&out).unwrap().model, "X-T4");
        assert!(out.windows(12).any(|w| w == b"<x:xmpmeta/>"));
        assert_eq!(decode(&out).unwrap().width(), 8);
    }

    #[test]
    fn the_cameras_details_go_along() {
        let img = RgbImage::from_pixel(16, 16, image::Rgb([1, 2, 3]));
        let camera = xrp_camera::exif::test_jpeg(6, &[(0x1401, 3, vec![0x600])]);
        let jpeg = encode(&img, 90, Some(&camera)).unwrap();
        let exif = xrp_camera::exif::parse_jpeg(&jpeg).unwrap();
        assert_eq!((exif.model.as_str(), exif.orientation), ("X-T4", 1));
        assert_eq!(exif.fuji.get(&0x1401), Some(&vec![0x600]));
    }
}


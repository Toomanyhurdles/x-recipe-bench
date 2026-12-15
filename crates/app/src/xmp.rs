//! Per-photo notes kept in an XMP sidecar next to each RAF
//! (`DSCF1234.RAF` → `DSCF1234.xmp`), the convention Lightroom, Capture
//! One and digiKam use. Stars and the colour label go in the standard
//! fields (`xmp:Rating`, `xmp:Label`), so other programs see them; a
//! rejected photo has the standard rating -1. Crop, turning, exposure and
//! the export mark go in X Recipe Bench's own fields (`xrb:`), which other
//! programs ignore.
//!
//! A sidecar written by another program is never replaced: only our fields
//! in its first `rdf:Description` are changed, and everything else in the
//! file stays exactly as it was. The RAF itself is never touched.

use crate::orientation::Orientation;
use crate::photo::{Crop, Label, PhotoNote};
use std::path::{Path, PathBuf};

const NS_XMP: &str = "http://ns.adobe.com/xap/1.0/";
const NS_XRB: &str = "https://github.com/Toomanyhurdles/X-Recipe-Bench/ns/1.0/";
/// Marks a sidecar as one this app wrote from scratch (so it may remove it).
const OURS: &str = "X Recipe Bench";

/// The sidecar that belongs to a photo.
pub fn sidecar_of(raf: &Path) -> PathBuf {
    raf.with_extension("xmp")
}

/// Reads the notes from a photo's sidecar. `None` if there is none or it
/// holds nothing of ours or the standard rating and label.
pub fn read(raf: &Path) -> Option<PhotoNote> {
    let text = std::fs::read_to_string(sidecar_of(raf)).ok()?;
    parse(&text)
}

/// The notes in a sidecar's text.
pub fn parse(text: &str) -> Option<PhotoNote> {
    let mut note = PhotoNote::default();
    let mut found = false;
    if let Some(rating) = field(text, "xmp:Rating").and_then(|r| r.trim().parse::<f32>().ok()) {
        found = true;
        if rating < 0.0 {
            note.rejected = true;
        } else {
            note.stars = (rating.round() as i32).clamp(0, 5) as u8;
        }
    }
    if let Some(label) = field(text, "xmp:Label") {
        found = true;
        note.label = Label::from_name(&label);
    }
    if let Some(crop) = field(text, "xrb:Crop") {
        found = true;
        let n: Vec<f32> = crop.split_whitespace().filter_map(|v| v.parse().ok()).collect();
        if n.len() >= 4 {
            note.crop = Some(Crop {
                x: n[0],
                y: n[1],
                w: n[2],
                h: n[3],
                angle: n.get(4).copied().unwrap_or(0.0),
                vertical: n.get(5).copied().unwrap_or(0.0),
                horizontal: n.get(6).copied().unwrap_or(0.0),
            });
        }
    }
    if let Some(turn) = field(text, "xrb:Turn") {
        found = true;
        let mut parts = turn.split_whitespace();
        let turns = parts.next().and_then(|t| t.parse::<u8>().ok()).unwrap_or(0) % 4;
        let flip = parts.next() == Some("mirrored");
        note.orientation = Orientation { turns, flip };
    }
    if let Some(ev) = field(text, "xrb:ExposureThirds").and_then(|e| e.trim().parse::<i32>().ok()) {
        found = true;
        note.exposure_thirds = ev.clamp(-9, 9);
    }
    if let Some(mark) = field(text, "xrb:ExportMark") {
        found = true;
        note.export_mark = mark.trim().eq_ignore_ascii_case("true");
    }
    found.then_some(note)
}

/// A field's value, written either as an attribute (`xmp:Rating="3"`) or
/// as an element (`<xmp:Rating>3</xmp:Rating>`).
fn field(text: &str, name: &str) -> Option<String> {
    let attribute = format!("{name}=");
    let mut from = 0;
    while let Some(at) = text[from..].find(&attribute) {
        let start = from + at;
        // Must be a whole name: preceded by white space.
        if text[..start].ends_with(char::is_whitespace) {
            let rest = &text[start + attribute.len()..];
            let quote = rest.chars().next()?;
            if quote == '"' || quote == '\'' {
                let end = rest[1..].find(quote)?;
                return Some(unescape(&rest[1..1 + end]));
            }
        }
        from = start + attribute.len();
    }
    let open = format!("<{name}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&format!("</{name}>"))?;
    Some(unescape(text[start..start + end].trim()))
}

fn unescape(text: &str) -> String {
    text.replace("&quot;", "\"").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Our fields for a note: (name, value), `None` value = remove the field.
fn fields_of(note: &PhotoNote) -> Vec<(&'static str, Option<String>)> {
    let rating = if note.rejected { Some("-1".to_string()) } else if note.stars > 0 { Some(note.stars.to_string()) } else { None };
    let crop = note.crop.filter(|c| !c.is_none()).map(|c| {
        format!("{:.5} {:.5} {:.5} {:.5} {:.3} {:.4} {:.4}", c.x, c.y, c.w, c.h, c.angle, c.vertical, c.horizontal)
    });
    let turn = (!note.orientation.is_identity())
        .then(|| format!("{}{}", note.orientation.turns, if note.orientation.flip { " mirrored" } else { "" }));
    vec![
        ("xmp:Rating", rating),
        ("xmp:Label", note.label.map(|l| l.name().to_string())),
        ("xrb:Crop", crop),
        ("xrb:Turn", turn),
        ("xrb:ExposureThirds", (note.exposure_thirds != 0).then(|| note.exposure_thirds.to_string())),
        ("xrb:ExportMark", note.export_mark.then(|| "True".to_string())),
    ]
}

/// A sidecar of our own for a note.
fn fresh(note: &PhotoNote) -> String {
    let mut attributes = String::new();
    for (name, value) in fields_of(note) {
        if let Some(value) = value {
            attributes.push_str(&format!("\n    {name}=\"{}\"", escape(&value)));
        }
    }
    format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n\
         <x:xmpmeta xmlns:x=\"adobe:ns:meta/\" x:xmptk=\"{OURS}\">\n \
         <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n  \
         <rdf:Description rdf:about=\"\"\n    xmlns:xmp=\"{NS_XMP}\"\n    xmlns:xrb=\"{NS_XRB}\"{attributes}/>\n \
         </rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>\n"
    )
}

/// `existing` (another program's sidecar) with our fields set as in
/// `note`, everything else unchanged. `None` if it has no `rdf:Description`.
pub fn merged(existing: &str, note: &PhotoNote) -> Option<String> {
    let mut text = existing.to_string();
    // Element forms of the standard fields are updated in place.
    for (name, value) in fields_of(note) {
        let open = format!("<{name}>");
        let close = format!("</{name}>");
        if let (Some(start), true) = (text.find(&open), text.contains(&close)) {
            let end = text[start..].find(&close).map(|e| start + e + close.len())?;
            let replacement = value.map(|v| format!("{open}{}{close}", escape(&v))).unwrap_or_default();
            text.replace_range(start..end, &replacement);
        }
    }
    // The start tag of the first description.
    let start = text.find("<rdf:Description")?;
    let end = start + text[start..].find('>')?;
    let self_closing = text[..end].ends_with('/');
    let tag_end = if self_closing { end - 1 } else { end };
    let mut tag = text[start..tag_end].to_string();
    for (name, value) in fields_of(note) {
        // An element form was handled above; do not add an attribute too.
        if text.contains(&format!("<{name}>")) || text.contains(&format!("<{name} ")) {
            continue;
        }
        tag = remove_attribute(&tag, name);
        if let Some(value) = value {
            tag.push_str(&format!("\n    {name}=\"{}\"", escape(&value)));
        }
    }
    if tag.contains("xrb:") && !tag.contains("xmlns:xrb=") {
        tag.push_str(&format!("\n    xmlns:xrb=\"{NS_XRB}\""));
    }
    if tag.contains("xmp:") && !tag.contains("xmlns:xmp=") && !text.contains("xmlns:xmp=") {
        tag.push_str(&format!("\n    xmlns:xmp=\"{NS_XMP}\""));
    }
    text.replace_range(start..tag_end, &tag);
    Some(text)
}

fn remove_attribute(tag: &str, name: &str) -> String {
    let key = format!("{name}=");
    let Some(at) = tag.find(&key).filter(|at| tag[..*at].ends_with(char::is_whitespace)) else { return tag.to_string() };
    let value_start = at + key.len();
    let Some(quote) = tag[value_start..].chars().next() else { return tag.to_string() };
    let Some(close) = tag[value_start + 1..].find(quote) else { return tag.to_string() };
    let end = value_start + 1 + close + 1;
    let begin = tag[..at].trim_end().len();
    format!("{}{}", &tag[..begin], &tag[end..])
}

/// Writes a photo's notes. A sidecar of our own with nothing left in it is
/// removed; another program's sidecar keeps its own content.
pub fn write(raf: &Path, note: &PhotoNote) -> Result<(), String> {
    let path = sidecar_of(raf);
    let existing = std::fs::read_to_string(&path).ok();
    let text = match &existing {
        Some(old) if !old.contains(&format!("x:xmptk=\"{OURS}\"")) => {
            merged(old, note).ok_or_else(|| format!("{} is not a sidecar this app can add to.", path.display()))?
        }
        _ if note.is_empty() => {
            return match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Could not remove {}: {e}", path.display())),
                _ => Ok(()),
            };
        }
        _ => fresh(note),
    };
    if existing.as_deref() == Some(text.as_str()) {
        return Ok(());
    }
    craft_atomic::atomic_write(&path, text.as_bytes()).map_err(|e| format!("Could not write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note() -> PhotoNote {
        PhotoNote {
            stars: 4,
            crop: Some(Crop { x: 0.1, y: 0.2, w: 0.5, h: 0.6, angle: 1.5, vertical: 0.12, horizontal: 0.0 }),
            orientation: Orientation { turns: 1, flip: true },
            label: Some(Label::Green),
            rejected: false,
            export_mark: true,
            exposure_thirds: -2,
        }
    }

    #[test]
    fn our_own_sidecar_round_trips() {
        let text = fresh(&note());
        let back = parse(&text).unwrap();
        assert_eq!(back.stars, 4);
        assert_eq!(back.label, Some(Label::Green));
        assert_eq!(back.orientation, Orientation { turns: 1, flip: true });
        assert_eq!((back.exposure_thirds, back.export_mark), (-2, true));
        let c = back.crop.unwrap();
        assert!((c.vertical - 0.12).abs() < 1e-4 && (c.angle - 1.5).abs() < 1e-3);
        let rejected = parse(&fresh(&PhotoNote { rejected: true, ..Default::default() })).unwrap();
        assert!(rejected.rejected && rejected.stars == 0);
    }

    #[test]
    fn another_programs_sidecar_keeps_its_content() {
        let lightroom = "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\" x:xmptk=\"Adobe XMP Core\">\n<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n <rdf:Description rdf:about=\"\"\n    xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\"\n    xmlns:crs=\"http://ns.adobe.com/camera-raw-settings/1.0/\"\n   xmp:Rating=\"2\"\n   crs:Exposure2012=\"+0.50\">\n  <crs:ToneCurve><rdf:Seq><rdf:li>0, 0</rdf:li></rdf:Seq></crs:ToneCurve>\n </rdf:Description>\n</rdf:RDF>\n</x:xmpmeta>";
        let out = merged(lightroom, &note()).unwrap();
        assert!(out.contains("crs:Exposure2012=\"+0.50\""));
        assert!(out.contains("<rdf:li>0, 0</rdf:li>"));
        assert!(out.contains("xmlns:xrb="));
        assert!(!out.contains("xmp:Rating=\"2\""));
        let back = parse(&out).unwrap();
        assert_eq!((back.stars, back.label, back.export_mark), (4, Some(Label::Green), true));
        // Clearing our notes leaves only theirs.
        let cleared = merged(&out, &PhotoNote::default()).unwrap();
        assert!(!cleared.contains("xrb:Crop") && !cleared.contains("xmp:Rating") && cleared.contains("crs:Exposure2012"));
    }

    #[test]
    fn element_forms_are_read_and_updated() {
        let text = "<rdf:Description rdf:about=\"\"><xmp:Rating>3</xmp:Rating><xmp:Label>Red</xmp:Label></rdf:Description>";
        let n = parse(text).unwrap();
        assert_eq!((n.stars, n.label), (3, Some(Label::Red)));
        let out = merged(text, &PhotoNote { stars: 5, ..Default::default() }).unwrap();
        assert!(out.contains("<xmp:Rating>5</xmp:Rating>") && !out.contains("<xmp:Label>"));
    }

    #[test]
    fn files_are_written_and_an_empty_own_sidecar_is_removed() {
        let dir = std::env::temp_dir().join(format!("xrb-xmp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let raf = dir.join("DSCF0001.RAF");
        write(&raf, &note()).unwrap();
        assert_eq!(read(&raf).unwrap().stars, 4);
        write(&raf, &PhotoNote::default()).unwrap();
        assert!(!sidecar_of(&raf).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

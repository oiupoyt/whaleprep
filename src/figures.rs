use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::UNIX_EPOCH;

use crate::assets::short_hash;

/// Sizes and versions of the question figures, looked up when first shown. There are thousands, so
/// their content is not read: a new date or length counts as a new version.
#[derive(Default)]
pub struct Figures {
    folder: PathBuf,
    known: Mutex<HashMap<String, Figure>>,
}

#[derive(Clone)]
pub(crate) struct Figure {
    pub version: String,
    /// Width and height in CSS pixels, if the file says.
    pub size: Option<(u32, u32)>,
}

impl Figures {
    pub fn new(static_folder: &Path) -> Self {
        Self { folder: static_folder.join("qimg"), known: Mutex::default() }
    }

    /// Looks up a name that `bank::rich` has checked, such as "a.webp" or "nta/a.webp".
    pub(crate) fn get(&self, name: &str) -> Option<Figure> {
        if let Some(figure) = self.known.lock().unwrap_or_else(PoisonError::into_inner).get(name) {
            return Some(figure.clone());
        }
        let figure = look(&self.folder.join(name)).ok()?;
        self.known.lock().unwrap_or_else(PoisonError::into_inner).insert(name.to_string(), figure.clone());
        Some(figure)
    }
}

fn look(path: &Path) -> std::io::Result<Figure> {
    let file = std::fs::File::open(path)?;
    let about = file.metadata()?;
    let changed = about.modified()?.duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let mut head = Vec::new();
    file.take(4096).read_to_end(&mut head)?;
    let size = webp_size(&head).or_else(|| svg_size(&String::from_utf8_lossy(&head)));
    Ok(Figure { version: short_hash(&[&changed.to_le_bytes(), &about.len().to_le_bytes()]), size })
}

fn webp_size(b: &[u8]) -> Option<(u32, u32)> {
    if b.get(..4)? != b"RIFF" || b.get(8..12)? != b"WEBP" {
        return None;
    }
    let number = |at: usize, bytes: usize| Some(b.get(at..at + bytes)?.iter().rev().fold(0, |n, byte| n << 8 | u32::from(*byte)));
    match b.get(12..16)? {
        b"VP8 " if b.get(23..26)? == [0x9d, 0x01, 0x2a] => Some((number(26, 2)? & 0x3fff, number(28, 2)? & 0x3fff)),
        b"VP8L" if *b.get(20)? == 0x2f => number(21, 4).map(|bits| ((bits & 0x3fff) + 1, (bits >> 14 & 0x3fff) + 1)),
        b"VP8X" => Some((number(24, 3)? + 1, number(27, 3)? + 1)),
        _ => None,
    }
}

/// Uses the width and height on the svg element, or its viewBox without them.
fn svg_size(text: &str) -> Option<(u32, u32)> {
    let mut rest = text;
    while let Some(at) = rest.find("<!--") {
        // Comments may hold old tags.
        let end = rest[at..].find("-->")?;
        if rest[..at].contains("<svg") {
            break;
        }
        rest = &rest[at + end + 3..];
    }
    let tag = rest.split_once("<svg")?.1.split('>').next()?;
    let attribute = |name: &str| {
        let after = tag.split(name).skip(1).find_map(|after| after.trim_start().strip_prefix('='))?.trim_start();
        let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        after[1..].split(quote).next()
    };
    let stated = || Some((pixels(attribute(" width").or_else(|| attribute("\twidth")).or_else(|| attribute("\nwidth"))?)?, pixels(attribute(" height").or_else(|| attribute("\theight")).or_else(|| attribute("\nheight"))?)?));
    let from_box = || {
        let mut numbers = attribute("viewBox")?.split([' ', ',']).filter(|n| !n.is_empty()).skip(2).map(|n| n.parse::<f64>().ok());
        Some((numbers.next()??, numbers.next()??))
    };
    let (width, height) = stated().or_else(from_box)?;
    let whole = |n: f64| (0.5..100_000.0).contains(&n).then(|| n.round().max(1.0) as u32);
    Some((whole(width)?, whole(height)?))
}

/// A CSS length in pixels. A percentage has none.
fn pixels(length: &str) -> Option<f64> {
    let length = length.trim();
    let unit = length.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    let number: f64 = length[..length.len() - unit.len()].parse().ok()?;
    let scale = match unit {
        "" | "px" => 1.0,
        "in" => 96.0,
        "cm" => 96.0 / 2.54,
        "mm" => 96.0 / 25.4,
        "pt" => 96.0 / 72.0,
        "pc" => 16.0,
        _ => return None,
    };
    Some(number * scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webp_sizes_in_all_three_forms() {
        let file = |kind: &[u8], rest: &[u8]| [b"RIFF\0\0\0\0WEBP", kind, b"\0\0\0\0", rest].concat();
        assert_eq!(webp_size(&file(b"VP8 ", &[0, 0, 0, 0x9d, 1, 0x2a, 0x80, 0x02, 0xc8, 0x00])), Some((640, 200)));
        // 640 x 200 lossless: 639 in the low 14 bits, 199 in the next 14.
        let bits = (639u32 | 199 << 14).to_le_bytes();
        assert_eq!(webp_size(&file(b"VP8L", &[&[0x2f], &bits[..]].concat())), Some((640, 200)));
        assert_eq!(webp_size(&file(b"VP8X", &[0, 0, 0, 0, 0x7f, 0x02, 0, 0xc7, 0, 0])), Some((640, 200)));
        for broken in [&b"RIFF"[..], b"", &file(b"VP8 ", &[0; 4]), &file(b"ALPH", &[0; 20]), b"not a picture at all, just text"] {
            assert_eq!(webp_size(broken), None);
        }
    }

    #[test]
    fn svg_sizes_in_the_units_they_use() {
        for (tag, want) in [
            (r#"<svg width="120" height="60">"#, Some((120, 60))),
            (r#"<svg width="1.5in" height="36pt" viewBox="0 0 9 9">"#, Some((144, 48))),
            ("<svg xmlns:v=\"a\"\n\t\twidth='2.54cm'\theight='25.4mm'>", Some((96, 96))),
            (r#"<svg width="100%" height="100%" viewBox="0 0 300 150">"#, Some((300, 150))),
            (r#"<svg viewBox="0,0,30,15" stroke-width="4">"#, Some((30, 15))),
            (r#"<!-- <svg width="9" height="9"> --><svg width="5" height="6"><!-- x -->"#, Some((5, 6))),
            (r#"<svg width="0" height="6">"#, None),
            ("<svg>", None),
            ("plain text", None),
        ] {
            assert_eq!(svg_size(tag), want, "{tag}");
        }
    }
}

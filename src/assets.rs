use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Write;
use std::ops::Range;
use std::path::Path;

use anyhow::Context;
use axum::body::{Body, Bytes};
use axum::http::header::{ACCEPT_ENCODING, CACHE_CONTROL, CONTENT_ENCODING, CONTENT_TYPE, ETAG, IF_NONE_MATCH, VARY};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use sha2::{Digest, Sha256};

/// For an address whose version matches the file: it never changes.
pub(crate) const FOREVER: HeaderValue = HeaderValue::from_static("public, max-age=31536000, immutable");
const SHORT: HeaderValue = HeaderValue::from_static("public, max-age=300");

/// Everything in the static folder except the question figures, read and compressed once at start.
///
/// A version covers a file and all it refers to, so a change reaches every page that needs it and
/// leaves the rest in the browser. References inside scripts and stylesheets get their versions here.
#[derive(Default)]
pub struct Assets(HashMap<String, Asset>);

struct Asset {
    version: String,
    kind: &'static str,
    plain: Bytes,
    gzip: Option<Bytes>,
    brotli: Option<Bytes>,
    imports: Vec<String>,
}

impl Assets {
    pub fn load(folder: &Path) -> anyhow::Result<Self> {
        let mut files = BTreeMap::new();
        read(folder, "", &mut files).with_context(|| format!("cannot read the static files in {}", folder.display()))?;
        let references: BTreeMap<&str, Vec<Reference>> = files.iter().map(|(name, content)| (name.as_str(), references(name, content, &files))).collect();
        let versions: HashMap<&str, String> = files.keys().map(|name| (name.as_str(), version(name, &files, &references))).collect();

        let mut assets = HashMap::new();
        for (name, content) in &files {
            let kind = kind(name);
            let plain = with_versions(content, &references[name.as_str()], &versions);
            let (gzip, brotli) = if is_text(kind) { (Some(gzip(&plain)?), Some(brotli(&plain)?)) } else { (None, None) };
            let imports = references[name.as_str()].iter().filter(|r| r.is_import).map(|r| r.target.clone()).collect();
            assets.insert(name.clone(), Asset { version: versions[name.as_str()].clone(), kind, plain: plain.into(), gzip, brotli, imports });
        }
        Ok(Self(assets))
    }

    /// The address to use in a page, for a name such as "css/base.css".
    pub fn address(&self, name: &str) -> String {
        match self.0.get(name) {
            Some(asset) => format!("/static/{name}?v={}", asset.version),
            None => {
                tracing::error!("a page asks for the missing static file {name}");
                format!("/static/{name}")
            }
        }
    }

    /// The addresses of all modules that a script imports before it can run, at any depth.
    pub fn modules(&self, name: &str) -> Vec<String> {
        let (mut found, mut next) = (Vec::new(), 0);
        let imports = |name: &str| self.0.get(name).map(|asset| asset.imports.clone()).unwrap_or_default();
        let mut todo = imports(name);
        while let Some(module) = todo.get(next).cloned() {
            next += 1;
            if module != name && !found.contains(&module) {
                todo.extend(imports(&module));
                found.push(module);
            }
        }
        found.iter().map(|module| self.address(module)).collect()
    }

    /// The reply for a file, or `None` if there is no such file.
    pub(crate) fn reply(&self, name: &str, query: Option<&str>, asked: &HeaderMap) -> Option<Response> {
        let asset = self.0.get(name)?;
        let tag = format!("W/\"{}\"", asset.version);
        let is_current = query.and_then(|query| query.strip_prefix("v=")) == Some(asset.version.as_str());
        let mut reply = if asked.get(IF_NONE_MATCH).and_then(|tags| tags.to_str().ok()).is_some_and(|tags| tags.contains(&tag)) {
            StatusCode::NOT_MODIFIED.into_response()
        } else {
            let packed = [("br", &asset.brotli), ("gzip", &asset.gzip)].into_iter().find_map(|(name, body)| Some((name, body.as_ref().filter(|_| accepts(asked, name))?)));
            let mut reply = Body::from(packed.map_or(&asset.plain, |(_, body)| body).clone()).into_response();
            reply.headers_mut().insert(CONTENT_TYPE, HeaderValue::from_static(asset.kind));
            if let Some((name, _)) = packed {
                reply.headers_mut().insert(CONTENT_ENCODING, HeaderValue::from_static(name));
            }
            reply
        };
        let headers = reply.headers_mut();
        headers.insert(CACHE_CONTROL, if is_current { FOREVER } else { SHORT });
        headers.insert(ETAG, HeaderValue::try_from(tag).ok()?);
        if asset.brotli.is_some() {
            headers.insert(VARY, HeaderValue::from_static("accept-encoding"));
        }
        Some(reply)
    }
}

/// The first characters of a hash, enough to tell versions of one file apart.
pub(crate) fn short_hash(parts: &[&[u8]]) -> String {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    hash.finalize().iter().take(5).map(|byte| format!("{byte:02x}")).collect()
}

fn read(folder: &Path, prefix: &str, files: &mut BTreeMap<String, Vec<u8>>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else { continue };
        let path = format!("{prefix}{name}");
        if name.starts_with('.') || path == "qimg" {
            continue;
        }
        if entry.path().is_dir() {
            read(&entry.path(), &format!("{path}/"), files)?;
        } else {
            files.insert(path, std::fs::read(entry.path())?);
        }
    }
    Ok(())
}

/// A place in a script or stylesheet that names another static file.
struct Reference {
    at: Range<usize>,
    target: String,
    /// An `import ... from`, which the browser follows before running the script.
    is_import: bool,
}

/// Finds quoted relative addresses in scripts, and `url(...)` in stylesheets. Anything that does not
/// name a file in the folder is left alone.
fn references(name: &str, content: &[u8], files: &BTreeMap<String, Vec<u8>>) -> Vec<Reference> {
    let Ok(text) = std::str::from_utf8(content) else { return Vec::new() };
    let openings: &[&str] = match name.rsplit_once('.') {
        Some((_, "js")) => &["'./", "\"./", "'../", "\"../"],
        Some((_, "css")) => &["url("],
        _ => return Vec::new(),
    };
    let mut found = Vec::new();
    for opening in openings {
        for (at, _) in text.match_indices(opening) {
            let mut start = at + if *opening == "url(" { 4 } else { 0 };
            let quote = text[start..].chars().next().filter(|c| matches!(c, '"' | '\''));
            start += quote.map_or(0, char::len_utf8);
            let Some(length) = text[start..].find(quote.unwrap_or(')')) else { continue };
            let at = start..start + length;
            let Some(target) = resolve(name, &text[at.clone()]).filter(|target| files.contains_key(target)) else { continue };
            let before = text[..start].trim_end_matches(['"', '\'']).trim_end();
            found.push(Reference { at, target, is_import: before.ends_with("from") || before.ends_with("import") });
        }
    }
    found.sort_by_key(|reference| reference.at.start);
    found
}

/// The name of the file that `address` means inside the file `from`.
fn resolve(from: &str, address: &str) -> Option<String> {
    let mut folders: Vec<&str> = from.split('/').collect();
    folders.pop();
    for part in address.split('/') {
        match part {
            "." => {}
            ".." => drop(folders.pop()?),
            part => folders.push(part),
        }
    }
    Some(folders.join("/"))
}

fn version(name: &str, files: &BTreeMap<String, Vec<u8>>, references: &BTreeMap<&str, Vec<Reference>>) -> String {
    let (mut used, mut todo) = (BTreeSet::new(), vec![name]);
    while let Some(name) = todo.pop() {
        if used.insert(name) {
            todo.extend(references[name].iter().map(|reference| reference.target.as_str()));
        }
    }
    let parts: Vec<&[u8]> = used.iter().flat_map(|name| [name.as_bytes(), files[*name].as_slice()]).collect();
    short_hash(&parts)
}

fn with_versions(content: &[u8], references: &[Reference], versions: &HashMap<&str, String>) -> Vec<u8> {
    let (mut out, mut done) = (Vec::with_capacity(content.len() + 13 * references.len()), 0);
    for Reference { at, target, .. } in references {
        out.extend_from_slice(&content[done..at.end]);
        out.extend_from_slice(format!("?v={}", versions[target.as_str()]).as_bytes());
        done = at.end;
    }
    out.extend_from_slice(&content[done..]);
    out
}

fn kind(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, end)| end) {
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("woff2") => "font/woff2",
        _ => "text/plain; charset=utf-8",
    }
}

fn is_text(kind: &str) -> bool {
    kind.starts_with("text/") || kind == "image/svg+xml"
}

fn gzip(plain: &[u8]) -> std::io::Result<Bytes> {
    let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    out.write_all(plain)?;
    Ok(out.finish()?.into())
}

fn brotli(plain: &[u8]) -> std::io::Result<Bytes> {
    // The best quality, 11, saves another 9% but takes twenty times as long, and the site is down meanwhile.
    let settings = brotli::enc::BrotliEncoderParams { quality: 6, size_hint: plain.len(), ..Default::default() };
    let mut out = Vec::new();
    brotli::BrotliCompress(&mut &plain[..], &mut out, &settings)?;
    Ok(out.into())
}

/// Whether `Accept-Encoding` names this encoding and does not rule it out with `q=0`.
fn accepts(asked: &HeaderMap, encoding: &str) -> bool {
    asked.get_all(ACCEPT_ENCODING).iter().filter_map(|line| line.to_str().ok()).flat_map(|line| line.split(',')).any(|one| {
        let (name, weight) = one.split_once(';').unwrap_or((one, "q=1"));
        let weight = weight.trim().strip_prefix("q=").and_then(|q| q.parse::<f32>().ok()).unwrap_or(1.0);
        name.trim().eq_ignore_ascii_case(encoding) && weight > 0.0
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(name: &str, text: &str) -> Vec<(String, bool)> {
        let files = ["js/a.js", "js/b.js", "k/k.js", "k/fonts/f.woff2"].map(|name| (name.to_string(), Vec::new())).into();
        references(name, text.as_bytes(), &files).into_iter().map(|r| (r.target, r.is_import)).collect()
    }

    #[test]
    fn references_are_found_in_every_form_we_use() {
        let one = |name: &str, import: bool| vec![(name.to_string(), import)];
        assert_eq!(found("js/x.js", "import { a, b } from './a.js';"), one("js/a.js", true));
        assert_eq!(found("js/x.js", "import{a}from\"./a.js\""), one("js/a.js", true));
        assert_eq!(found("js/x.js", "import './a.js';"), one("js/a.js", true));
        assert_eq!(found("js/x.js", "export * from './a.js';"), one("js/a.js", true));
        assert_eq!(found("js/x.js", "await import('../k/k.js')"), one("k/k.js", false));
        assert_eq!(found("js/x.js", "new URL('../k/k.js', import.meta.url)"), one("k/k.js", false));
        assert_eq!(found("k/k.css", "src:url(fonts/f.woff2) format('woff2')"), one("k/fonts/f.woff2", false));
        assert_eq!(found("css/x.css", "src:url(\"../k/fonts/f.woff2\")"), one("k/fonts/f.woff2", false));
        for nothing in ["import './none.js'", "'../../../etc/passwd'", "'./a.js", "url(data:image/png;base64,AA)", "'./'"] {
            assert_eq!(found("js/x.js", nothing), [], "{nothing}");
        }
    }

    #[test]
    fn modules_are_listed_once_and_a_circle_ends() {
        let asset = |imports: &[&str]| Asset { version: "1".into(), kind: "", plain: Bytes::new(), gzip: None, brotli: None, imports: imports.iter().map(|i| i.to_string()).collect() };
        let assets = Assets([("a", asset(&["b", "c"])), ("b", asset(&["d", "c"])), ("c", asset(&["d", "a"])), ("d", asset(&[]))].map(|(name, asset)| (name.to_string(), asset)).into());
        assert_eq!(assets.modules("a"), ["/static/b?v=1", "/static/c?v=1", "/static/d?v=1"]);
        assert!(assets.modules("d").is_empty() && assets.modules("none").is_empty());
    }
}

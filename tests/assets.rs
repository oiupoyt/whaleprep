mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::Path;

use common::papers::user;
use common::{Client, TempDir, TestApp};
use serde_json::json;

const YEAR: &str = "public, max-age=31536000, immutable";

fn write(folder: &Path, name: &str, text: impl AsRef<[u8]>) {
    let path = folder.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The app with these static files instead of its own.
async fn with_files(files: &[(&str, &str)]) -> (TestApp, TempDir) {
    let folder = TempDir::new();
    for (name, text) in files {
        write(folder.path(), name, text);
    }
    let dir = folder.path().to_path_buf();
    (common::spawn_with(move |cfg| cfg.static_dir = dir).await, folder)
}

fn header(r: &reqwest::Response, name: &str) -> String {
    r.headers().get(name).map(|value| value.to_str().unwrap().to_string()).unwrap_or_default()
}

/// Every quoted or bracketed address in a page, script or stylesheet that carries a version.
fn versioned(text: &str) -> BTreeSet<String> {
    let parts = text.split(['"', '\'', '(', ')', ' ', '>']);
    parts.filter(|part| part.contains("?v=")).map(|part| part.replace("&#38;", "&")).collect()
}

/// Turns an address found in `from` into a path on the site.
fn resolve(from: &str, address: &str) -> String {
    let base = reqwest::Url::parse("http://x").unwrap().join(from).unwrap();
    let url = base.join(address).unwrap();
    format!("{}?{}", url.path(), url.query().unwrap_or_default())
}

async fn every_page(t: &TestApp, c: &Client) -> BTreeMap<String, String> {
    let done = c.sit_real(1).await;
    c.submit(&done).await;
    let open = c.sit_real(1).await;
    let session = c.practise("unit=1").await;
    let share = t.share_url(&t.paper_of(&open).await).await;
    let mut pages = BTreeMap::new();
    for path in ["/practice", "/papers", "/papers/new", "/mistakes", "/you", "/privacy", "/terms", "/", &format!("/exam/{open}"), &format!("/result/{done}"), &format!("/practice/{session}"), &share] {
        pages.insert(path.to_string(), c.page(path).await);
    }
    let visitor = t.with_cookie("");
    for path in ["/", "/sign-in", "/nope"] {
        pages.insert(format!("visitor {path}"), visitor.get(path).await.text().await.unwrap());
    }
    pages.insert("newcomer".into(), t.login("Newcomer").await.page("/").await);
    pages
}

#[tokio::test]
async fn every_static_address_has_a_version_that_lasts_a_year() {
    let (t, c) = user().await;
    let mut todo = BTreeSet::new();
    for (path, page) in every_page(&t, &c).await {
        for part in page.split("/static/").skip(1) {
            let address = part.split(['"', '\'', ' ', '<']).next().unwrap();
            assert!(address.contains("?v="), "{path} has /static/{address}");
        }
        todo.extend(versioned(&page).into_iter().map(|address| resolve("/", address.trim_start_matches(&t.ctx.cfg.origin))));
    }
    let mut seen = BTreeSet::new();
    while let Some(path) = todo.pop_first() {
        if !seen.insert(path.clone()) {
            continue;
        }
        let r = t.get(&path).await;
        assert_eq!((r.status().as_u16(), header(&r, "cache-control").as_str()), (200, YEAR), "{path}");
        if path.contains(".js?") || path.contains(".css?") {
            todo.extend(versioned(&r.text().await.unwrap()).iter().map(|address| resolve(&path, address)));
        }
    }
    for name in ["js/exam.js", "js/spoken.js", "katex/katex.min.js", "katex/auto-render.min.js", "katex/katex.min.css", "katex/fonts/KaTeX_Main-Regular.woff2", "fonts/jost-latin-wght-normal.woff2", "share.png"] {
        assert!(seen.iter().any(|path| path.starts_with(&format!("/static/{name}?v="))), "{name} was not reached: {seen:?}");
    }
}

#[tokio::test]
async fn a_change_gives_new_addresses_to_what_uses_it_and_nothing_else() {
    let files = [
        ("js/exam.js", "import { a } from './math.js';\nimport('../katex/k.js');"),
        ("js/math.js", "import { b } from \"./spoken.js\";\nconst s = new URL('../whale.svg', import.meta.url);"),
        ("js/spoken.js", "export const b = 1;"),
        ("js/other.js", "export const c = './nothing.js';"),
        ("katex/k.js", "1"),
        ("css/a.css", "@font-face{src:url(../fonts/f.woff2)} .b{background:url('../whale.svg')}"),
        ("fonts/f.woff2", "font"),
        ("whale.svg", "<svg/>"),
    ];
    let versions = async |t: &TestApp| {
        let mut all = BTreeMap::new();
        for (name, _) in files {
            all.insert(name, t.ctx.assets.address(name));
        }
        all
    };
    let (t, _keep) = with_files(&files).await;
    let before = versions(&t).await;
    let exam = t.get(&before["js/exam.js"]).await.text().await.unwrap();
    assert!(exam.contains(&format!("from '.{}'", before["js/math.js"].trim_start_matches("/static/js"))), "{exam}");
    assert!(exam.contains(&format!("import('..{}')", before["katex/k.js"].trim_start_matches("/static"))), "{exam}");
    let css = t.get(&before["css/a.css"]).await.text().await.unwrap();
    assert!(css.contains(&format!("url(..{})", before["fonts/f.woff2"].trim_start_matches("/static"))), "{css}");
    assert_eq!(t.get(&before["js/other.js"]).await.text().await.unwrap(), files[3].1, "a file that is not there is left alone");

    let mut changed = files;
    changed[2].1 = "export const b = 2;";
    let (t, _keep) = with_files(&changed).await;
    let after = versions(&t).await;
    let moved: Vec<_> = files.iter().map(|(name, _)| *name).filter(|name| before[name] != after[name]).collect();
    assert_eq!(moved, ["js/exam.js", "js/math.js", "js/spoken.js"]);
}

/// An open page still asks for the files it was made with, after the server has newer ones.
#[tokio::test]
async fn an_old_or_missing_version_gets_the_current_file_for_a_short_time() {
    let (t, _keep) = with_files(&[("css/a.css", "a{}")]).await;
    for path in ["/static/css/a.css", "/static/css/a.css?v=0000000000", "/static/css/a.css?x=1"] {
        let r = t.get(path).await;
        assert_eq!((r.status().as_u16(), header(&r, "cache-control").as_str()), (200, "public, max-age=300"), "{path}");
        assert_eq!((header(&r, "content-type").as_str(), r.text().await.unwrap().as_str()), ("text/css; charset=utf-8", "a{}"));
    }
    for path in ["/static/css/none.css", "/static/", "/static/css", "/static/../Cargo.toml", "/static/%2e%2e/Cargo.toml", "/static/qimg/none.webp"] {
        let r = t.get(path).await;
        assert_eq!((r.status().as_u16(), header(&r, "cache-control").as_str()), (404, "no-store"), "{path}");
    }
}

#[tokio::test]
async fn a_browser_that_has_the_file_is_told_so() {
    let (t, _keep) = with_files(&[("css/a.css", "a{}")]).await;
    let r = t.get("/static/css/a.css").await;
    let tag = header(&r, "etag");
    let ask = async |tag: &str| t.http.get(t.url("/static/css/a.css")).header("if-none-match", tag).send().await.unwrap();
    let r = ask(&tag).await;
    assert_eq!((r.status().as_u16(), header(&r, "cache-control").as_str()), (304, "public, max-age=300"));
    assert!(r.bytes().await.unwrap().is_empty());
    assert_eq!(ask("W/\"other\"").await.status(), 200);
}

#[tokio::test]
async fn text_is_compressed_the_best_way_the_browser_knows() {
    let t = common::spawn().await;
    let get = async |path: &str, accept: &str| {
        let r = t.http.get(t.url(path)).header("accept-encoding", accept).send().await.unwrap();
        (header(&r, "content-encoding"), header(&r, "vary").to_lowercase(), r.bytes().await.unwrap().to_vec())
    };
    let unpacked = |encoding: &str, bytes: &[u8]| {
        let mut out = Vec::new();
        match encoding {
            "br" => brotli::Decompressor::new(bytes, 4096).read_to_end(&mut out).unwrap(),
            "gzip" => flate2::read::GzDecoder::new(bytes).read_to_end(&mut out).unwrap(),
            _ => panic!("{encoding}"),
        };
        out
    };
    for path in [t.ctx.assets.address("katex/katex.min.js"), t.ctx.assets.address("css/base.css"), "/privacy".into()] {
        let (encoding, vary, plain) = get(&path, "identity").await;
        assert!(encoding.is_empty() && vary.contains("accept-encoding"), "{path}: {encoding} {vary}");
        // Brotli made afresh for each page takes megabytes of memory and saves nothing over gzip.
        let best = if path.starts_with("/static/") { "br" } else { "gzip" };
        for (accept, want) in [("gzip, deflate, br, zstd", best), ("gzip", "gzip"), ("br;q=0, gzip", "gzip")] {
            let (encoding, vary, bytes) = get(&path, accept).await;
            assert_eq!((encoding.as_str(), vary.contains("accept-encoding")), (want, true), "{path} {accept}");
            assert!(bytes.len() * 2 < plain.len(), "{path} {accept}: {} of {}", bytes.len(), plain.len());
            assert_eq!(unpacked(&encoding, &bytes), plain, "{path} {accept}");
        }
    }
    for name in ["fonts/jost-latin-wght-normal.woff2", "share.png"] {
        assert_eq!(get(&t.ctx.assets.address(name), "gzip, br").await.0, "", "{name} is compressed already");
    }
}

/// Finding imports one after another costs a round trip each.
#[tokio::test]
async fn pages_name_every_module_they_need_up_front() {
    let (t, c) = user().await;
    let session = c.practise("unit=1").await;
    let page = c.page(&format!("/practice/{session}")).await;
    let preloaded: Vec<&str> = page.split(r#"<link rel="modulepreload" href=""#).skip(1).map(|rest| rest.split('"').next().unwrap()).collect();
    for name in ["js/question.js", "js/math.js", "js/spoken.js", "js/sea.js", "js/feedback.js", "js/post.js", "katex/katex.min.js"] {
        assert!(preloaded.contains(&t.ctx.assets.address(name).as_str()), "{name}: {preloaded:?}");
    }
    t.edit_bank(r"UPDATE questions SET stem='<p>No maths</p>'").await;
    let page = c.page(&format!("/practice/{session}")).await;
    assert!(!page.contains("katex"), "KaTeX is large, so only when it is needed: {page}");
    // Options count too. Without its numericals, the unit always opens on a question with options.
    t.edit_bank(r#"UPDATE questions SET options='["a","$$x$$","c","d"]' WHERE kind='MCQ'; UPDATE questions SET answer=NULL WHERE kind='NUM'"#).await;
    assert!(c.page(&format!("/practice/{}", c.practise("unit=2").await)).await.contains("katex"));
}

/// A lossy WebP, enough of one to tell its size.
fn webp(width: u16, height: u16) -> Vec<u8> {
    let mut b = b"RIFF\0\0\0\0WEBPVP8 \0\0\0\0\0\0\0\x9d\x01\x2a".to_vec();
    b.extend(width.to_le_bytes());
    b.extend(height.to_le_bytes());
    b
}

#[tokio::test]
async fn figures_come_with_their_size() {
    let (t, keep) = with_files(&[]).await;
    write(keep.path(), "qimg/a.webp", webp(640, 200));
    write(keep.path(), "qimg/nta/b.webp", webp(90, 45));
    write(keep.path(), "qimg/c.svg", r#"<?xml version="1.0"?><!-- <svg width="1"> --><svg xmlns="x" width="1.5in" height="0.5in" viewBox="0 0 108 36">"#);
    write(keep.path(), "qimg/d.webp", "not a picture");
    t.edit_bank(
        r#"UPDATE questions SET stem='<img src="/static/qimg/a.webp" alt="Figure"> <img src="/static/qimg/nta/b.webp" alt="Figure">',
           options='["<img src=\"/static/qimg/c.svg\" alt=\"Figure\">","<img src=\"/static/qimg/d.webp\" alt=\"Figure\">","<img src=\"/static/qimg/gone.webp\" alt=\"Figure\">","D"]' WHERE id=1"#,
    )
    .await;
    let c = t.login("Asha").await;
    let a = c.sit_real(1).await;
    let q = c.exam_data(&a).await["questions"][0].clone();
    let stem = q["stem"].as_str().unwrap().to_string();
    assert!(stem.contains(r#"alt="Figure" width="640" height="200">"#) && stem.contains(r#"alt="Figure" width="90" height="45">"#), "{stem}");
    let options: Vec<&str> = q["options"].as_array().unwrap().iter().map(|o| o.as_str().unwrap()).collect();
    assert!(options[0].ends_with(r#"alt="Figure" width="144" height="48">"#), "{}", options[0]);
    assert!(options[1].ends_with(r#"alt="Figure">"#), "{}", options[1]);
    assert_eq!(options[2], r#"<img src="/static/qimg/gone.webp" alt="Figure">"#);

    let address = stem.split('"').nth(1).unwrap();
    assert!(address.starts_with("/static/qimg/a.webp?v="));
    let r = t.get(address).await;
    assert_eq!((r.status().as_u16(), header(&r, "cache-control").as_str()), (200, YEAR));
    assert_eq!(header(&t.get("/static/qimg/a.webp?v=0").await, "cache-control"), "public, max-age=604800");
    assert_eq!(json!(c.exam_data(&a).await["questions"][0]["stem"]), json!(stem), "the same on every load");
}

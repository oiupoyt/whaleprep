use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::SystemTime;

use anyhow::Context;
use serde::Serialize;
use sqlx::sqlite::SqliteExecutor;

use crate::App;
use crate::error::Error;
use crate::papers::when;
use crate::figures::{Figure, Figures};
use crate::papers::RealPaper;

const FIGURES: &str = "/static/qimg/";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(rename_all = "UPPERCASE")]
pub enum Kind {
    Mcq,
    Num,
    Multi,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(rename_all = "lowercase")]
pub enum Exam {
    #[default]
    Main,
    Advanced,
    Neet,
}

impl Exam {
    pub fn of(name: Option<&str>) -> Self {
        match name {
            Some("advanced") => Self::Advanced,
            Some("neet") => Self::Neet,
            _ => Self::Main,
        }
    }

    pub fn name(self) -> &'static str {
        match self { Self::Main => "main", Self::Advanced => "advanced", Self::Neet => "neet" }
    }

    pub fn track(self) -> Track {
        match self { Self::Neet => Track::Neet, _ => Track::Jee }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(rename_all = "lowercase")]
pub enum Track {
    #[default]
    Jee,
    Neet,
}

impl Track {
    pub fn of(name: Option<&str>) -> Self {
        if name == Some("neet") { Self::Neet } else { Self::Jee }
    }

    pub fn name(self) -> &'static str {
        match self { Self::Jee => "jee", Self::Neet => "neet" }
    }

    pub fn default_exam(self) -> Exam {
        match self { Self::Jee => Exam::Main, Self::Neet => Exam::Neet }
    }

    pub fn exam(self, name: Option<&str>) -> Exam {
        match self {
            Self::Jee => match Exam::of(name) { Exam::Neet => Exam::Main, exam => exam },
            Self::Neet => Exam::Neet,
        }
    }
}

#[derive(Clone, Debug, sqlx::FromRow)]
pub struct Question {
    pub id: i64,
    pub unit_id: i64,
    pub unit: String,
    pub subject: String,
    pub kind: Kind,
    pub stem: String,
    #[sqlx(json)]
    pub options: Vec<String>,
    /// `None` when the answer is not verified; such a question is never marked.
    pub answer: Option<String>,
    pub solution: String,
    pub difficulty: String,
    pub year: i64,
    /// The day and shift of its paper. Older questions only have a year.
    pub date: Option<String>,
    pub shift: Option<i64>,
    pub source_label: Option<String>,
}

impl Question {
    /// Only JEE Advanced questions are marked as advanced.
    pub fn is_advanced(&self) -> bool {
        self.source_label.as_deref().is_some_and(|label| label.starts_with("JEE Advanced"))
    }

    /// Where it was asked, such as "JEE Main, 7 April 2025, evening shift", "AIEEE 2010" or "JEE Advanced 2019, Paper 1".
    pub fn source(&self) -> String {
        if let Some(label) = self.source_label.as_deref() {
            return label.to_string();
        }
        match self.date.as_deref().zip(self.shift).and_then(|(date, shift)| when(date, shift)) {
            Some(when) => format!("JEE Main, {when}"),
            None if self.year < 2013 => format!("AIEEE {}", self.year),
            None => format!("JEE Main {}", self.year),
        }
    }
}

/// Loads questions in the order of `ids`. An id missing from the bank is an error.
pub async fn questions<'e>(db: impl SqliteExecutor<'e>, ids: &[i64]) -> Result<Vec<Question>, Error> {
    let found = held(db, ids).await?;
    let missing = missing(ids, &found);
    if !missing.is_empty() {
        return Err(anyhow::anyhow!("questions not in the bank: {missing:?}").into());
    }
    Ok(found)
}

/// Loads the questions of an existing paper, with `None` for any a newer bank has dropped. A bank
/// with none of them is taken to be the wrong bank, which is an error.
pub async fn paper_questions<'e>(db: impl SqliteExecutor<'e>, ids: &[i64]) -> Result<Vec<Option<Question>>, Error> {
    let found = held(db, ids).await?;
    let missing = missing(ids, &found);
    if found.is_empty() && !ids.is_empty() {
        return Err(anyhow::anyhow!("none of the paper's questions are in the bank: {missing:?}").into());
    }
    if !missing.is_empty() {
        tracing::warn!("a paper has questions that are not in the bank: {missing:?}");
    }
    let mut found: HashMap<i64, Question> = found.into_iter().map(|q| (q.id, q)).collect();
    Ok(ids.iter().map(|id| found.remove(id)).collect())
}

fn missing(ids: &[i64], found: &[Question]) -> Vec<i64> {
    let found: HashSet<i64> = found.iter().map(|q| q.id).collect();
    ids.iter().copied().filter(|id| !found.contains(id)).collect()
}

/// Loads the questions the bank holds, in the order of `ids`.
pub(crate) async fn held<'e>(db: impl SqliteExecutor<'e>, ids: &[i64]) -> Result<Vec<Question>, Error> {
    Ok(sqlx::query_as(
        "SELECT q.id, u.id AS unit_id, u.name AS unit, u.subject, q.kind, q.stem, q.options, q.answer, q.solution, q.difficulty, q.year, p.date, p.shift, q.source_label
         FROM json_each(?) want
         JOIN bank.questions q ON q.id=want.value
         JOIN bank.topics t ON t.id=q.topic_id
         JOIN bank.units u ON u.id=t.unit_id
         LEFT JOIN bank.papers p ON p.id=q.paper_id
         ORDER BY want.key",
    )
    .bind(sqlx::types::Json(ids))
    .fetch_all(db)
    .await?)
}

/// A unit with something to ask.
#[derive(Clone, sqlx::FromRow)]
pub struct Unit {
    pub id: i64,
    pub name: String,
    pub subject: String,
    /// The class it is taught in, 11 or 12.
    pub grade: i64,
    pub questions: i64,
    pub exam: Exam,
}

/// What the bank holds, counted once: it means reading every question, and most pages need it.
pub(crate) struct Facts {
    file: (SystemTime, u64),
    units: Vec<Unit>,
    papers: Vec<RealPaper>,
}

/// The file's date and length tell when to count again. In use the bank never changes, but tests edit it.
async fn facts(app: &App) -> Result<Arc<Facts>, Error> {
    let about = tokio::fs::metadata(&app.cfg.bank_db).await.context("cannot find the question bank")?;
    let file = (about.modified().context("the bank's file has no date")?, about.len());
    let mut known = app.facts.lock().await;
    if let Some(facts) = known.as_ref().filter(|facts| facts.file == file) {
        return Ok(facts.clone());
    }
    let units = sqlx::query_as(
        "SELECT u.id, u.name, u.subject, u.grade, u.exam, count(*) AS questions
         FROM bank.units u JOIN bank.topics t ON t.unit_id=u.id JOIN bank.questions q ON q.topic_id=t.id
         WHERE q.in_syllabus=1 AND q.answer IS NOT NULL
         GROUP BY u.id ORDER BY CASE u.subject WHEN 'Physics' THEN 0 WHEN 'Chemistry' THEN 1 ELSE 2 END, u.ord, u.id",
    )
    .fetch_all(&app.db)
    .await?;
    let papers = sqlx::query_as(
        "SELECT p.id, p.title, p.date, p.shift, p.year, p.minutes, p.expected, count(q.id) AS held, count(q.id)-count(q.answer) AS unmarked
         FROM bank.papers p JOIN bank.questions q ON q.paper_id=p.id
         WHERE p.published=1 GROUP BY p.id ORDER BY p.date DESC, p.shift DESC",
    )
    .fetch_all(&app.db)
    .await?;
    let facts = Arc::new(Facts { file, units, papers });
    *known = Some(facts.clone());
    Ok(facts)
}

/// Main units in teaching order. Those on topics NTA has removed have no usable question, so they are left out.
pub async fn units(app: &App) -> Result<Vec<Unit>, Error> {
    units_for(app, Exam::Main).await
}

/// The units of one exam in teaching order.
pub async fn units_for(app: &App, exam: Exam) -> Result<Vec<Unit>, Error> {
    Ok(facts(app).await?.units.iter().filter(|unit| unit.exam == exam).cloned().collect())
}

/// Published papers, newest first.
pub(crate) async fn published(app: &App) -> Result<Vec<RealPaper>, Error> {
    Ok(facts(app).await?.papers.clone())
}

/// Whether a question's text or options hold maths, which needs KaTeX.
pub(crate) fn has_maths(q: &Question) -> bool {
    let maths = |text: &str| [r"\(", r"\[", "$$"].iter().any(|mark| text.contains(mark));
    maths(&q.stem) || q.options.iter().any(|option| maths(option))
}

/// Whether a student could have given this as an answer. A blank is possible.
pub(crate) fn is_possible(kind: Kind, value: &str) -> bool {
    value.is_empty()
        || match kind {
            Kind::Mcq => matches!(value, "A" | "B" | "C" | "D"),
            Kind::Num => value.len() <= 20 && is_decimal(value.strip_prefix('-').unwrap_or(value)),
            Kind::Multi => value.len() <= 4 && value.bytes().all(|b| (b'A'..=b'D').contains(&b))
                && value.bytes().zip(value.bytes().skip(1)).all(|(a, b)| a < b),
        }
}

fn is_decimal(s: &str) -> bool {
    let (whole, part) = s.split_once('.').unwrap_or((s, "0"));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    digits(whole) && digits(part) && !part.is_empty() && !s.is_empty()
}

/// A whole-number answer needs the exact value. Others may be rounded to two decimals, as NTA accepts,
/// or be off by 0.1%, plus a hair for float error.
pub fn is_right(kind: Kind, answer: &str, given: &str) -> bool {
    let (answer, given) = (answer.trim(), given.trim());
    if given.is_empty() {
        return false;
    }
    match kind {
        Kind::Mcq | Kind::Multi => given.eq_ignore_ascii_case(answer),
        Kind::Num => match (answer.parse::<f64>(), given.parse::<f64>()) {
            (Ok(answer), Ok(given)) if answer.fract() == 0.0 => given == answer,
            (Ok(answer), Ok(given)) => (given - answer).abs() <= (answer.abs() * 1e-3).max(0.005) + 1e-6,
            _ => false,
        },
    }
}

/// What a multi answer loses or gains when it is not fully right: a wrong pick costs 2, only right picks give 1 each.
pub(crate) fn multi_marks(answer: &str, given: &str) -> i64 {
    if given.bytes().any(|b| !answer.as_bytes().contains(&b)) { -2 } else { given.len() as i64 }
}

/// Cleans question HTML for display: keeps the tags below without attributes and figures from
/// /static/qimg/, and escapes the rest. The importer cleans too; this guards against edited rows.
pub fn rich(s: &str, figures: &Figures) -> String {
    const ALLOWED: &[&str] = &[
        "br", "p", "sup", "sub", "b", "strong", "i", "em", "u", "ol", "ul",
        "li", "table", "tbody", "thead", "tr", "th", "td", "span",
    ];
    // Any other `<` is maths such as `\(a < 0\)`. Dropping it would unbalance the KaTeX delimiters.
    fn is_tag_start(after_lt: &str) -> bool {
        matches!(after_lt.chars().next(), Some('a'..='z' | 'A'..='Z' | '/' | '!' | '?'))
    }
    let mut o = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(idx) = rest.find('<') {
        let (text, after) = rest.split_at(idx);
        for c in text.chars() {
            match c {
                '&' => o.push_str("&amp;"),
                '>' => o.push_str("&gt;"),
                other => o.push(other),
            }
        }
        let after_lt = &after[1..];
        if !is_tag_start(after_lt) {
            o.push_str("&lt;");
            rest = after_lt;
            continue;
        }
        if after_lt.get(..3).is_some_and(|name| name.eq_ignore_ascii_case("img"))
            && !after_lt[3..].starts_with(|c: char| c.is_alphanumeric())
            && let Some((clean, after_tag)) = image(&after_lt[3..], figures)
        {
            o.push_str(&clean.unwrap_or_default());
            rest = after_tag;
        } else if let Some(end) = after.find('>') {
            let inner = after[1..end].trim();
            let (closing, name) = match inner.strip_prefix('/') {
                Some(r) => (true, r.split_whitespace().next().unwrap_or("")),
                None => (false, inner.split_whitespace().next().unwrap_or("")),
            };
            let name = name.trim_end_matches('/').to_ascii_lowercase();
            let has_attrs = inner.contains(char::is_whitespace) && !inner.ends_with('/');
            if !has_attrs && ALLOWED.contains(&name.as_str()) {
                o.push('<');
                if closing {
                    o.push('/');
                }
                o.push_str(&name);
                if !closing && inner.ends_with('/') {
                    o.push('/');
                }
                o.push('>');
            }
            rest = &after[end + 1..];
        } else {
            o.push_str("&lt;");
            rest = &after[1..];
        }
    }
    for c in rest.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '>' => o.push_str("&gt;"),
            other => o.push(other),
        }
    }
    o
}

/// Reads an img tag from just after `<img`. Gives a tag rebuilt from its src and alt, with its version and size, or `None` if
/// it is not a plain local figure, and the text after it. An unfinished tag gives `None` overall.
fn image<'a>(tag: &'a str, figures: &Figures) -> Option<(Option<String>, &'a str)> {
    let (mut src, mut alt): (Option<&str>, Option<&str>) = (None, None);
    let mut has_handler = false;
    let mut rest = tag;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
        if let Some(after_tag) = rest.strip_prefix('>') {
            let src = src.filter(|src| !has_handler && is_figure(src));
            let alt = alt.map(|alt| format!(r#" alt="{}""#, quote_safe(alt))).unwrap_or_default();
            let tag = src.map(|src| match src.strip_prefix(FIGURES).and_then(|name| figures.get(name)) {
                Some(Figure { version, size: Some((width, height)) }) => format!(r#"<img src="{src}?v={version}"{alt} width="{width}" height="{height}">"#),
                Some(Figure { version, size: None }) => format!(r#"<img src="{src}?v={version}"{alt}>"#),
                None => format!(r#"<img src="{src}"{alt}>"#),
            });
            return Some((tag, after_tag));
        }
        let end = rest.find(|c: char| c.is_ascii_whitespace() || matches!(c, '/' | '>' | '='))?;
        let name = rest[..end].to_ascii_lowercase();
        rest = rest[end..].trim_ascii_start();
        let mut value = "";
        if let Some(raw) = rest.strip_prefix('=') {
            let raw = raw.trim_ascii_start();
            (value, rest) = match raw.chars().next()? {
                quote @ ('"' | '\'') => raw[1..].split_once(quote)?,
                _ => raw.split_at(raw.find(|c: char| c.is_ascii_whitespace() || c == '>')?),
            };
        }
        // Browsers use the first of a repeated attribute.
        match name.as_str() {
            "src" => src = src.or(Some(value)),
            "alt" => alt = alt.or(Some(value)),
            _ => has_handler |= name.starts_with("on"),
        }
    }
}

/// Figures lie in /static/qimg/, and those from NTA's own papers in nta/ inside it.
pub(crate) fn is_figure(src: &str) -> bool {
    src.strip_prefix(FIGURES).is_some_and(|path| {
        let file = path.strip_prefix("nta/").unwrap_or(path);
        file.starts_with(|c: char| c != '.') && file.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    })
}

/// Leaves `&` alone, so entities in the source keep their meaning.
fn quote_safe(s: &str) -> String {
    s.replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_says_where_it_was_asked() {
        let asked = |year, sitting: Option<(&str, i64)>, label: Option<&str>| Question {
            id: 1, unit_id: 1, unit: String::new(), subject: String::new(), kind: Kind::Mcq, stem: String::new(), options: vec![], answer: None, solution: String::new(), difficulty: String::new(),
            year, date: sitting.map(|(date, _)| date.into()), shift: sitting.map(|(_, shift)| shift), source_label: label.map(Into::into),
        }.source();
        assert_eq!(asked(2025, Some(("2025-04-07", 2)), None), "JEE Main, 7 April 2025, evening shift");
        assert_eq!([asked(2013, None, None), asked(2012, None, None)], ["JEE Main 2013", "AIEEE 2012"]);
        assert_eq!(asked(2019, None, Some("JEE Advanced 2019, Paper 1")), "JEE Advanced 2019, Paper 1");
    }

    #[test]
    fn multi_answers_keep_the_letters_in_order() {
        for good in ["A", "D", "AB", "ACD", "ABCD"] { assert!(is_possible(Kind::Multi, good), "{good}"); }
        for bad in [" ", "a", "E", "AA", "BA", "BCE", "ABCDE"] { assert!(!is_possible(Kind::Multi, bad), "{bad:?}"); }
        assert!(is_right(Kind::Multi, "ABD", "ABD"));
        assert!(!is_right(Kind::Multi, "ABD", "AB"));
        assert!(!is_right(Kind::Multi, "ABD", "ABC"));
    }

    fn rich(s: &str) -> String {
        super::rich(s, &Figures::default())
    }

    #[test]
    fn option_letters_ignore_case_and_spaces() {
        assert!(is_right(Kind::Mcq, "A", "A"));
        assert!(is_right(Kind::Mcq, "A", " a "));
        assert!(!is_right(Kind::Mcq, "A", "B"));
    }

    #[test]
    fn a_blank_is_never_right() {
        for blank in ["", "  "] {
            assert!(!is_right(Kind::Mcq, "A", blank));
            assert!(!is_right(Kind::Mcq, "", blank));
            assert!(!is_right(Kind::Num, "0", blank));
        }
    }

    #[test]
    fn whole_answers_need_the_exact_value() {
        for (answer, same) in [("20", " 20 "), ("20", "20.0"), ("20.0", "20"), ("9525", "9525"), ("-7", "-7.00"), ("0", "0")] {
            assert!(is_right(Kind::Num, answer, same), "{answer} {same}");
        }
        for (answer, other) in [("20", "20.01"), ("9525", "9516"), ("9525", "9525.5"), ("-7", "7"), ("-7", "-7.001"), ("0", "0.0000001")] {
            assert!(!is_right(Kind::Num, answer, other), "{answer} {other}");
        }
    }

    #[test]
    fn other_numbers_may_be_rounded_to_two_decimals_or_off_by_a_tenth_of_a_percent() {
        for (answer, near) in [
            ("0.3675", "0.37"), ("0.3675", "0.3675"), ("0.3675", ".3625"), ("-0.3675", "-0.37"), ("0.25", "0.255"),
            ("20.5", "20.52"), ("20.5", "20.48"), ("1234.5", "1235.7"),
        ] {
            assert!(is_right(Kind::Num, answer, near), "{answer} {near}");
        }
        for (answer, far) in [
            ("0.3675", "0.38"), ("0.3675", "0.36"), ("0.3675", "0.4"), ("-0.3675", "0.37"), ("0.25", "0.256"),
            ("20.5", "20.53"), ("20.5", "21"), ("1234.5", "1235.8"),
        ] {
            assert!(!is_right(Kind::Num, answer, far), "{answer} {far}");
        }
    }

    #[test]
    fn text_that_is_not_a_number_is_wrong() {
        for given in ["abc", "inf", "NaN", "2,0"] {
            assert!(!is_right(Kind::Num, "20", given) && !is_right(Kind::Num, "20.5", given), "{given}");
        }
    }

    #[test]
    fn raw_less_than_in_math_survives() {
        let input = r"<p>B. \(\operatorname{Im}\left(z_{1}\right) < 0\) and \(\operatorname{Im}\left(z_{2}\right) > 0\)</p>";
        let out = rich(input);
        // The `<` must be escaped, not eaten; delimiters stay balanced.
        assert!(out.contains("&lt;"), "raw < must become &lt;: {out}");
        assert_eq!(out.matches(r"\(").count(), 2, "both openers survive: {out}");
        assert_eq!(out.matches(r"\)").count(), 2, "both closers survive: {out}");
    }

    #[test]
    fn real_tags_still_pass_through() {
        let out = rich("<p>Hello <b>world</b><br>line</p>");
        assert_eq!(out, "<p>Hello <b>world</b><br>line</p>");
    }

    #[test]
    fn script_tags_still_stripped() {
        let out = rich("<p>x</p><script>alert(1)</script>");
        assert!(!out.contains("script"), "script tags must go: {out}");
        assert!(out.contains("alert(1)"), "inner text stays: {out}");
    }

    #[test]
    fn stray_lt_at_end_escaped() {
        let out = rich("a < b and c <");
        assert_eq!(out, "a &lt; b and c &lt;");
    }

    #[test]
    fn local_question_image_survives() {
        let out = rich(r#"see figure <img src="/static/qimg/abc-123.png"> below"#);
        assert!(out.contains(r#"<img src="/static/qimg/abc-123.png">"#), "local img must pass: {out}");
    }

    #[test]
    fn remote_image_dropped() {
        let out = rich(r#"x <img src="https://evil.example/x.png"> y"#);
        assert!(!out.contains("<img"), "remote img must be dropped: {out}");
        assert!(out.contains("x") && out.contains("y"), "text around it stays: {out}");
    }

    #[test]
    fn img_with_event_handler_dropped() {
        let out = rich(r#"<img src="/static/qimg/a.png" onerror="alert(1)">"#);
        assert!(!out.contains("onerror"), "handlers must go: {out}");
        assert!(!out.contains("<img"), "unsafe img must go entirely: {out}");
    }

    #[test]
    fn figure_with_on_in_its_name_survives() {
        let tag = r#"<img src="/static/qimg/photon-1a.webp">"#;
        assert_eq!(rich(tag), tag);
    }

    #[test]
    fn figures_from_nta_papers_have_their_own_folder() {
        let tag = r#"<img src="/static/qimg/nta/1lsg5s187-stem-1a2b3c4d.webp" alt="Figure">"#;
        assert_eq!(rich(tag), tag);
        for path in [
            "nta/", "nta", "nta/../x", "nta/..", "nta/.hidden", "nta//a.webp", "/nta/a.webp", "nta/nta/a.webp", "nta/other/a.webp",
            "other/a.webp", "NTA/a.webp", "nta\\a.webp", "nta/%2e%2e/a.webp", "../nta/a.webp", "nta/a.webp?x", "",
        ] {
            let shown = rich(&format!(r#"<img src="/static/qimg/{path}" alt="Figure">"#));
            // A file called "nta" is an ordinary figure name.
            assert_eq!(shown.is_empty(), path != "nta", "{path}: {shown}");
        }
    }

    #[test]
    fn image_is_rebuilt_from_src_and_alt() {
        let out = rich(r#"<img class="x" width=20 alt="One ray" src='/static/qimg/a.webp' style="position:fixed" />"#);
        assert_eq!(out, r#"<img src="/static/qimg/a.webp" alt="One ray">"#);
    }

    #[test]
    fn every_form_of_event_handler_drops_the_image() {
        for attr in [r#" ONERROR="x()""#, " onload=x()", "/onerror=x()", "\nonclick='x()'", " onfocus"] {
            let out = rich(&format!(r#"a<img src="/static/qimg/a.png"{attr}>b"#));
            assert_eq!(out, "ab", "{attr}");
        }
    }

    #[test]
    fn only_the_real_src_is_checked() {
        for tag in [
            r#"<img data-src="/static/qimg/a.png" src="https://evil.example/x.png">"#,
            r#"<img alt='src="/static/qimg/a.png"' src="https://evil.example/x.png">"#,
            r#"<img src="https://evil.example/x.png" src="/static/qimg/a.png">"#,
            r#"<img src="/static/qimg/../../sign-out">"#,
            r#"<img src="/static/qimg/">"#,
            r#"<img alt="no source">"#,
        ] {
            assert_eq!(rich(tag), "", "{tag}");
        }
    }

    #[test]
    fn alt_text_cannot_leave_its_quotes() {
        let out = rich(r#"<img src="/static/qimg/a.png" alt='x > 0 "><script>'>end"#);
        assert_eq!(out, r#"<img src="/static/qimg/a.png" alt="x &gt; 0 &quot;&gt;&lt;script&gt;">end"#);
    }

    #[test]
    fn unfinished_image_is_shown_as_text() {
        assert_eq!(rich(r#"a <img src="/static/qimg/a.png"#), r#"a &lt;img src="/static/qimg/a.png"#);
    }
}

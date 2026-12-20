//! The SDK's documentation site (ADR 0080): `cargo xtask c64 --site` → `out/c64/site/`.
//!
//! - `en/` and `de/`: every page in both languages; a page without its German text shows the English
//!   one with a note;
//! - `assets/`: the style, the scripts and the search indexes;
//! - `pictures/`: the pictures the pages show.
//!
//! The pages come from:
//! - the guide's Markdown (`GUIDE`);
//! - the effect articles;
//! - the examples (picture, explanation, source);
//! - the API reference (rustdoc's JSON, `api.rs`);
//! - every source file a page links to.

pub mod api;
pub mod apng;
pub mod check;
pub mod diagrams;
pub mod highlight;
pub mod layout;
pub mod markdown;
pub mod tools;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use layout::{Framed, Lang};
use markdown::{escape, Heading};

use crate::util::{R, root};

/// The guide's pages: (page in the site, its English source in the repository). D4 replaces these
/// with `docs/sdk/en/`; the German sources go to `docs/sdk/de/` with the same names.
/// The guide's pages, in the order of the navigation: (page, English source). The German one is the
/// same name under `docs/sdk/de/` (`german_source`).
const GUIDE: &[(&str, &str)] = &[
    ("index.html", "docs/sdk/en/index.md"),
    ("start.html", "docs/sdk/en/start.md"),
    ("machine.html", "docs/sdk/en/machine.md"),
    ("graphics.html", "docs/sdk/en/graphics.md"),
    ("input.html", "docs/sdk/en/input.md"),
    ("sound.html", "docs/sdk/en/sound.md"),
    ("interrupts.html", "docs/sdk/en/interrupts.md"),
    ("memory.html", "docs/sdk/en/memory.md"),
    ("disks.html", "docs/sdk/en/disks.md"),
    ("effects/index.html", "docs/sdk/en/effects/index.md"),
    ("debugging.html", "docs/sdk/en/debugging.md"),
];

/// The source of a German page, if there is one: `docs/sdk/de/<page>.md`.
fn german_source(page: &str) -> PathBuf {
    root().join("docs/sdk/de").join(page.replace(".html", ".md"))
}

/// What the build made: the numbers for the test's report.
pub struct Report {
    pub pages: usize,
    pub entries: usize,
    pub german_entries: usize,
    pub german_stale: usize,
    /// German pages that show the English text (no `docs/sdk/de/` page, or an API page without its German).
    pub untranslated: Vec<String>,
    pub pictures: usize,
    pub problems: Vec<String>,
}

/// A page before its frame.
struct Page {
    url: String,
    title: String,
    kind: String,
    body: String,
    headings: Vec<Heading>,
    /// Words for the search.
    text: String,
    records: Vec<Record>,
    translated: bool,
}

/// One result the search can find.
struct Record {
    title: String,
    url: String,
    kind: String,
    summary: String,
}

/// Where the links of a Markdown file in the repository go.
struct Sources<'a> {
    /// The API, for links written as Rust paths (`` [`vic::BORDER`] ``).
    api: &'a api::Api,
    /// Repository path → site URL (`@/…`), for the pages the site has.
    pages: HashMap<PathBuf, String>,
    /// Pictures to copy: repository path → `pictures/…`.
    pictures: std::cell::RefCell<BTreeMap<PathBuf, String>>,
    /// Source files and folders the pages link to, which get pages of their own.
    sources: std::cell::RefCell<BTreeSet<PathBuf>>,
    /// The examples that move: a link to the picture `c64-rs/<crate>/examples/<name>.png` shows the animation.
    anims: &'a BTreeMap<String, PathBuf>,
}

impl Sources<'_> {
    /// A link from the Markdown file `from` (repository path) to `target`.
    fn resolve(&self, from: &Path, target: &str) -> Option<String> {
        if target.starts_with("http://") || target.starts_with("https://") || target.starts_with('#') || target.starts_with("mailto:") {
            return Some(target.to_string());
        }
        // A page of the site itself (`@/examples/index.html`); the site check finds a wrong one.
        if target.starts_with("@/") {
            return Some(target.to_string());
        }
        // An entry of the API, named as a program names it.
        if !target.contains(['/', '.', '#']) || target.contains("::") {
            if let Some(u) = self.api.link_path(target) {
                return Some(u);
            }
        }
        let (path, anchor) = match target.split_once('#') {
            Some((p, a)) => (p, format!("#{a}")),
            None => (target, String::new()),
        };
        let repo = check::normalize(&from.parent()?.join(path));
        let abs = root().join(&repo);
        if let Some(u) = self.pages.get(&repo) {
            return Some(format!("{u}{anchor}"));
        }
        if !abs.exists() {
            return None;
        }
        let ext = repo.extension().and_then(|e| e.to_str()).unwrap_or("");
        if matches!(ext, "png" | "svg" | "jpg") {
            if ext == "png" && repo.parent().is_some_and(|d| d.ends_with("examples")) && repo.starts_with("c64-rs") {
                let stem = repo.file_stem()?.to_string_lossy();
                if self.anims.contains_key(stem.as_ref()) {
                    return Some(format!("@@/pictures/anim/{stem}.png"));
                }
            }
            let name = format!("pictures/{}", repo.to_string_lossy().replace('/', "--"));
            self.pictures.borrow_mut().insert(repo, name.clone());
            return Some(format!("@@/{name}"));
        }
        // A source file or folder: a page that shows it.
        self.sources.borrow_mut().insert(repo.clone());
        Some(format!("{}{anchor}", source_url(&repo)))
    }
}

fn source_url(repo: &Path) -> String {
    let s = repo.to_string_lossy();
    if root().join(repo).is_dir() {
        format!("@/source/{s}/index.html")
    } else {
        format!("@/source/{s}.html")
    }
}

/// FNV-1a, 64 bits: the fingerprint of an English text that a German one translates.
/// The key of a code block's picture (`c64-rs/doc-pictures/<key>.png`), from its lines as written,
/// rustdoc's hidden lines (`# `) with them; spaces at the ends and empty lines don't count.
pub fn picture_key(lines: &[&str]) -> String {
    let text: Vec<&str> = lines
        .iter()
        .map(|l| {
            let t = l.trim();
            t.strip_prefix("# ").map(str::trim).unwrap_or(if t == "#" { "" } else { t })
        })
        .filter(|l| !l.is_empty())
        .collect();
    fingerprint(&text.join("\n"))[..12].to_string()
}

pub fn fingerprint(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.trim().bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// The German texts of the API: `docs/sdk/de/api/*.md`, each entry begins with a line
/// `<!-- entry: <key> en:<fingerprint> -->`. Returns (key → (text, fingerprint)).
fn german_api() -> R<HashMap<String, (String, String)>> {
    let mut out = HashMap::new();
    let dir = root().join("docs/sdk/de/api");
    let Ok(rd) = std::fs::read_dir(&dir) else { return Ok(out) };
    let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "md")).collect();
    files.sort();
    for f in files {
        german_sections(&f, "entry", &mut out)?;
    }
    Ok(out)
}

/// The German texts of the examples (what their first comment says): `docs/sdk/de/examples.md`, each beginning
/// with `<!-- example: <name> en:<fingerprint> -->`.
fn german_examples() -> R<HashMap<String, (String, String)>> {
    let mut out = HashMap::new();
    let f = root().join("docs/sdk/de/examples.md");
    if f.exists() {
        german_sections(&f, "example", &mut out)?;
    }
    Ok(out)
}

/// The sections of a German file: `<!-- <tag>: <key> en:<fingerprint> -->`, then the text.
fn german_sections(f: &Path, tag: &str, out: &mut HashMap<String, (String, String)>) -> R<()> {
    let text = std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
    let start = format!("<!-- {tag}: ");
    let mut cur: Option<(String, String, String)> = None;
    for l in text.lines() {
        if let Some(rest) = l.trim().strip_prefix(start.as_str()).and_then(|r| r.strip_suffix(" -->")) {
            if let Some((k, t, fp)) = cur.take() {
                out.insert(k, (t.trim().to_string(), fp));
            }
            let (key, fp) = rest.split_once(" en:").ok_or_else(|| format!("{}: `{l}`: want `<!-- {tag}: <key> en:<fingerprint> -->`", f.display()))?;
            cur = Some((key.trim().to_string(), String::new(), fp.trim().to_string()));
        } else if let Some((_, t, _)) = cur.as_mut() {
            t.push_str(l);
            t.push('\n');
        }
    }
    if let Some((k, t, fp)) = cur {
        out.insert(k, (t.trim().to_string(), fp));
    }
    Ok(())
}

/// Builds the site into `out`, from rustdoc's JSON in `json`.
/// `anims`: the examples that move, and their APNG (`c64examples::animations`).
pub fn build(json: &Path, out: &Path, anims: &BTreeMap<String, PathBuf>) -> R<Report> {
    let _ = std::fs::remove_dir_all(out);
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut problems = Vec::new();

    // The crates: `c64` first, then the others.
    let mut names: Vec<String> = std::fs::read_dir(json)
        .map_err(|e| format!("{}: {e}", json.display()))?
        .flatten()
        .filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().into_owned()).filter(|_| e.path().extension().is_some_and(|x| x == "json")))
        .collect();
    names.sort_by_key(|n| (n != "c64", n.clone()));
    let api = api::Api::load(json, &names)?;
    let entries = api.entries();
    let german = german_api()?;
    let mut german_stale = 0;
    let mut untranslated = Vec::new();
    let mut texts_de = api::Texts::new();
    for (key, en) in &entries {
        if let Some((t, fp)) = german.get(key) {
            if *fp == fingerprint(en) {
                texts_de.insert(key.clone(), t.clone());
            } else {
                german_stale += 1;
            }
        }
    }
    // `SITE_GERMAN_TODO=<folder>`: what is missing or out of date, one file per crate, in the form of
    // `docs/sdk/de/api/<crate>.md` with the English still in it: a translator replaces the text under each line.
    if let Ok(dir) = std::env::var("SITE_GERMAN_TODO") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        for (key, en) in &entries {
            if german.get(key).is_some_and(|(_, fp)| *fp == fingerprint(en)) {
                continue;
            }
            let krate = key.split("::").next().unwrap_or(key).to_string();
            let f = files.entry(krate).or_default();
            f.push_str(&format!("<!-- entry: {key} en:{} -->\n{}\n\n", fingerprint(en), en.trim()));
        }
        for (krate, text) in files {
            let f = dir.join(format!("{krate}.md"));
            std::fs::write(&f, text).map_err(|e| format!("{}: {e}", f.display()))?;
        }
    }
    for k in german.keys() {
        if !entries.iter().any(|(e, _)| e == k) {
            problems.push(format!("docs/sdk/de/api: `{k}` isn't an entry of the API (any more)"));
        }
    }

    // The examples, and their German texts where they are up to date.
    let examples = crate::c64examples::examples()?;
    let mut examples_de: HashMap<String, String> = HashMap::new();
    {
        let german = german_examples()?;
        let mut todo = String::new();
        for (n, src) in &examples {
            let code = std::fs::read_to_string(src).map_err(|e| format!("{}: {e}", src.display()))?;
            let fp = fingerprint(&example_flat(&code));
            match german.get(n.as_str()) {
                Some((t, f)) if *f == fp => {
                    examples_de.insert(n.clone(), t.clone());
                }
                _ => todo.push_str(&format!("<!-- example: {n} en:{fp} -->\n{}\n\n", example_about(&code).trim())),
            }
        }
        for k in german.keys() {
            if !examples.iter().any(|(n, _)| n == k) {
                problems.push(format!("docs/sdk/de/examples.md: `{k}` isn't an example (any more)"));
            }
        }
        if let (Ok(dir), false) = (std::env::var("SITE_GERMAN_TODO"), todo.is_empty()) {
            let f = PathBuf::from(dir).join("examples.md");
            std::fs::write(&f, todo).map_err(|e| format!("{}: {e}", f.display()))?;
        }
    }
    let mut sources = Sources { api: &api, pages: HashMap::new(), pictures: Default::default(), sources: Default::default(), anims };
    for (page, src) in GUIDE {
        sources.pages.insert(PathBuf::from(src), format!("@/{page}"));
    }
    for e in effect_articles() {
        let stem = e.file_stem().unwrap().to_string_lossy().into_owned();
        sources.pages.insert(e.strip_prefix(root()).unwrap().to_path_buf(), format!("@/effects/{stem}.html"));
    }
    for t in tools::NAMES {
        sources.pages.insert(PathBuf::from(format!("docs/sdk/en/tools/{t}.md")), format!("@/tools/{t}.html"));
    }
    for (n, src) in &examples {
        sources.pages.insert(src.strip_prefix(root()).unwrap().to_path_buf(), format!("@/examples/{n}.html"));
    }
    for c in &api.crates {
        // `c64-rs/<crate>/src/lib.rs` → the crate's page.
        let dir = c.name.replace('_', "-");
        sources.pages.insert(PathBuf::from(format!("c64-rs/{dir}/src/lib.rs")), format!("@/api/{}/index.html", c.name));
    }

    for lang in [Lang::En, Lang::De] {
        let mut pages: Vec<Page> = Vec::new();
        // The guide.
        for (page, src) in GUIDE {
            pages.push(markdown_page(&sources, lang, page, Path::new(src), "guide", &mut problems)?);
        }
        // The effect articles, and an overview of them.
        // (Their overview is a page of the guide.)
        for e in effect_articles() {
            let stem = e.file_stem().unwrap().to_string_lossy().into_owned();
            let rel = e.strip_prefix(root()).unwrap().to_path_buf();
            pages.push(markdown_page(&sources, lang, &format!("effects/{stem}.html"), &rel, "effect", &mut problems)?);
        }
        // The pages to try things out.
        for t in tools::NAMES {
            let src = PathBuf::from(format!("docs/sdk/en/tools/{t}.md"));
            pages.push(markdown_page(&sources, lang, &format!("tools/{t}.html"), &src, "tool", &mut problems)?);
        }
        // The examples.
        let mut cards = String::new();
        for (n, src) in &examples {
            let german = if lang == Lang::De { examples_de.get(n.as_str()).map(String::as_str) } else { None };
            let (page, card) = example_page(&sources, lang, n, src, german, anims.contains_key(n.as_str()), &mut problems)?;
            cards.push_str(&card);
            pages.push(page);
        }
        pages.push(plain_page(lang, "examples/index.html", lang.t("examples"), "examples", &format!("<h1>{}</h1>\n<div class=\"gallery\">\n{cards}</div>\n", lang.t("examples"))));
        // The API.
        let texts = if lang == Lang::De { texts_de.clone() } else { api::Texts::new() };
        let api_pages = api.pages(&texts);
        if lang == Lang::En {
            for (path, _) in diagrams::ON_API_PAGES {
                if !api_pages.iter().any(|p| p.title == *path) {
                    problems.push(format!("diagrams::ON_API_PAGES: no API page {path}"));
                }
            }
        }
        for p in api_pages {
            problems.extend(p.errors.iter().map(|e| format!("{}: {e}", p.url)));
            let translated = lang == Lang::En || texts.contains_key(&p.title);
            let records = p
                .records
                .iter()
                .map(|(n, anchor, kind, summary)| Record { title: format!("{}::{n}", p.title), url: format!("{}#{anchor}", p.url), kind: kind.clone(), summary: plain(summary) })
                .chain(std::iter::once(Record { title: p.title.clone(), url: p.url.clone(), kind: p.kind.to_string(), summary: plain(&p.summary) }))
                .collect();
            pages.push(Page { url: p.url, title: p.title, kind: format!("api-{}", p.kind), body: p.body, headings: p.headings, text: p.text, records, translated });
        }
        // The overview of the crates.
        let mut crates = String::new();
        for c in &api.crates {
            let p = pages.iter().find(|p| p.url == format!("api/{}/index.html", c.name));
            let summary = p.and_then(|p| p.records.last()).map(|r| r.summary.clone()).unwrap_or_default();
            crates.push_str(&format!("<dt><a href=\"@/api/{0}/index.html\">{0}</a></dt><dd>{1}</dd>\n", c.name, escape(&summary)));
        }
        pages.push(plain_page(lang, "api/index.html", lang.t("api"), "api", &format!("<h1>{}</h1>\n<dl class=\"item-list\">\n{crates}</dl>\n", lang.t("api"))));
        // The source files the pages link to.
        let wanted: Vec<PathBuf> = sources.sources.borrow().iter().cloned().collect();
        for s in wanted {
            pages.push(source_page(lang, &s)?);
        }

        let nav = navigation(lang, &pages, &api);
        let dir = out.join(lang.code());
        for p in &pages {
            if !p.translated {
                untranslated.push(p.url.clone());
            }
            let html = layout::frame(&Framed { lang, url: &p.url, title: &p.title, kind: &p.kind, body: &p.body, headings: &p.headings, nav: &nav, translated: p.translated });
            write(&dir.join(&p.url), html.as_bytes())?;
        }
        write(&out.join(format!("assets/search-{}.js", lang.code())), search_index(&pages).as_bytes())?;
        if lang == Lang::De {
            let count = pages.len();
            let pictures = sources.pictures.borrow().len();
            // The pictures, the assets, the entrance.
            for (from, to) in sources.pictures.borrow().iter() {
                let bytes = std::fs::read(root().join(from)).map_err(|e| format!("{}: {e}", from.display()))?;
                write(&out.join(to), &bytes)?;
            }
            // The pictures of code blocks marked `picture` (`cargo xtask c64 --doc-pictures`); the check
            // finds a block whose picture is missing.
            for (name, file) in anims {
                let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
                write(&out.join(format!("pictures/anim/{name}.png")), &bytes)?;
            }
            for e in std::fs::read_dir(root().join("c64-rs/doc-pictures")).into_iter().flatten().flatten() {
                let bytes = std::fs::read(e.path()).map_err(|x| x.to_string())?;
                write(&out.join("pictures/doc").join(e.file_name()), &bytes)?;
            }
            for e in std::fs::read_dir(root().join("docs/sdk/assets")).map_err(|e| format!("docs/sdk/assets: {e}"))?.flatten() {
                // The tests of the tools' logic stay behind (case c64rs-site-js).
                if e.file_name().to_string_lossy().ends_with(".test.js") {
                    continue;
                }
                let bytes = std::fs::read(e.path()).map_err(|x| x.to_string())?;
                write(&out.join("assets").join(e.file_name()), &bytes)?;
            }
            // The machine's data for the tools, from the SDK's sources.
            let registers = tools::registers(&root().join("c64-rs/c64-sys/src"))?;
            write(&out.join("assets/c64data.js"), tools::data_js(&registers).as_bytes())?;
            write(&out.join("index.html"), ENTRANCE.as_bytes())?;
            problems.extend(check::check(out));
            return Ok(Report { pages: count, entries: entries.len(), german_entries: texts_de.len(), german_stale, untranslated, pictures, problems });
        }
    }
    unreachable!()
}

/// The site's front door: the reader's language, or English.
const ENTRANCE: &str = r#"<!DOCTYPE html>
<html><head><meta charset="utf-8"><title>C64 SDK for Rust</title>
<script>location.replace(((navigator.language || "en").startsWith("de") ? "de" : "en") + "/index.html");</script>
<meta http-equiv="refresh" content="0; url=en/index.html"></head>
<body><a href="en/index.html">English</a> · <a href="de/index.html">Deutsch</a></body></html>
"#;

fn write(path: &Path, bytes: &[u8]) -> R<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

fn effect_articles() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(root().join("docs/sdk/en/effects")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "md") && !p.ends_with("index.md")).collect();
    v.sort();
    v
}

/// Markdown to text, for the search's summaries.
fn plain(md: &str) -> String {
    md.replace('`', "").replace("**", "").replace(['[', ']'], "")
}

fn plain_page(lang: Lang, url: &str, title: &str, kind: &str, body: &str) -> Page {
    let _ = lang;
    Page {
        url: url.into(),
        title: title.into(),
        kind: kind.into(),
        body: body.into(),
        headings: Vec::new(),
        text: markdown::strip_tags(body),
        records: vec![Record { title: title.into(), url: url.into(), kind: "page".into(), summary: String::new() }],
        translated: true,
    }
}

/// A page from a Markdown file of the repository; in German from `docs/sdk/de/` if it is there.
fn markdown_page(sources: &Sources, lang: Lang, url: &str, src: &Path, kind: &str, problems: &mut Vec<String>) -> R<Page> {
    let de = german_source(url);
    let (file, translated) = if lang == Lang::De && de.exists() { (de.strip_prefix(root()).unwrap().to_path_buf(), true) } else { (src.to_path_buf(), lang == Lang::En) };
    let text = std::fs::read_to_string(root().join(&file)).map_err(|e| format!("{}: {e}", file.display()))?;
    // Links are resolved from the English file: the German one has the same name in `docs/sdk/de/`, and its
    // links point to the same pages.
    let link = |t: &str| sources.resolve(src, t);
    let code = |l: &str, c: &str| highlight::highlight(l, c);
    let r = markdown::render(&text, &markdown::Context { link: &link, code: &code, shift: 0, id_prefix: "" });
    if lang == Lang::En || translated {
        problems.extend(r.errors.iter().map(|e| format!("{}: {e}", file.display())));
    }
    let title = r.headings.first().map(|h| h.text.clone()).unwrap_or_else(|| url.to_string());
    let mut records = vec![Record { title: title.clone(), url: url.into(), kind: kind.into(), summary: api::summary(&first_paragraph(&text)) }];
    for h in r.headings.iter().filter(|h| h.level == 2) {
        records.push(Record { title: format!("{title} › {}", h.text), url: format!("{url}#{}", h.id), kind: kind.into(), summary: String::new() });
    }
    Ok(Page { url: url.into(), title, kind: kind.into(), body: r.html, headings: r.headings, text: r.text, records, translated })
}

fn first_paragraph(md: &str) -> String {
    md.split("\n\n").map(str::trim).find(|p| !p.is_empty() && !p.starts_with('#') && !p.starts_with("```") && !p.starts_with('>')).unwrap_or("").replace('\n', " ")
}

/// An example: its picture, what its first comment says, how to start it, and its source.
fn example_page(sources: &Sources, lang: Lang, name: &str, src: &Path, german: Option<&str>, moves: bool, problems: &mut Vec<String>) -> R<(Page, String)> {
    let code = std::fs::read_to_string(src).map_err(|e| format!("{}: {e}", src.display()))?;
    let rel = src.strip_prefix(root()).unwrap().to_path_buf();
    // The first comment lines: what it shows (in German from `docs/sdk/de/examples.md`).
    let about = german.map_or_else(|| example_about(&code), str::to_string);
    // Beside the source, under the example's name: `shop_terminal` is made from `shop.rs`.
    let picture = src.with_file_name(format!("{name}.png"));
    let pic = if picture.exists() { sources.resolve(&rel, &format!("{name}.png")) } else { None };
    let krate = rel.components().nth(1).map(|c| c.as_os_str().to_string_lossy().replace('-', "_")).unwrap_or_default();
    let link = |t: &str| sources.resolve(&rel, t);
    let hl = |l: &str, c: &str| highlight::highlight(l, c);
    let r = markdown::render(&about, &markdown::Context { link: &link, code: &hl, shift: 0, id_prefix: "" });
    problems.extend(r.errors.iter().map(|e| format!("{}: {e}", rel.display())));
    let lines = code.lines().count();
    let (start, run_text, source_text) = match lang {
        Lang::En => ("Start it", "In the SDK's folder, <code>cargo xtask c64 {n}</code> builds it into <code>out/c64/{n}.prg</code>; or copy it into a project of your own (<code>cargo c64 new</code>) as its <code>src/main.rs</code> and type <code>cargo c64 run</code>.", "The whole program"),
        Lang::De => ("Starten", "Im Ordner des SDK baut <code>cargo xtask c64 {n}</code> es nach <code>out/c64/{n}.prg</code>; oder kopieren Sie es als <code>src/main.rs</code> in ein eigenes Projekt (<code>cargo c64 new</code>) und tippen Sie <code>cargo c64 run</code>.", "Das ganze Programm"),
    };
    // What moves is shown moving (4 seconds from the moment of its picture, recorded in x64sc).
    let shown = if moves { Some(format!("@@/pictures/anim/{name}.png")) } else { pic.clone() };
    let figure = shown.map(|p| format!("<figure class=\"screen{}\"><img src=\"{p}\" alt=\"{name}\"></figure>\n", if moves { " moving" } else { "" })).unwrap_or_default();
    let body = format!(
        "<h1 class=\"item-title\"><span class=\"kind\">{ex}</span> {name}</h1>\n{figure}<div class=\"docblock\">{about}</div>\n<p class=\"meta\"><a href=\"@/api/{krate}/index.html\">{krate}</a> · {lines} {lines_word}</p>\n<h2 id=\"start\">{start}</h2>\n<p>{run}</p>\n<h2 id=\"source\">{source_text}</h2>\n<pre class=\"code\" data-lang=\"rust\"><code>{src}</code></pre>\n",
        ex = if lang == Lang::En { "Example" } else { "Beispiel" },
        about = r.html,
        lines_word = if lang == Lang::En { "lines" } else { "Zeilen" },
        run = run_text.replace("{n}", name),
        src = highlight::highlight("rust", code.trim_end()).unwrap_or_default(),
    );
    let card = format!(
        "<a class=\"card\" href=\"@/examples/{name}.html\">{}<span class=\"card-title\">{name}</span><span class=\"card-text\">{}</span></a>\n",
        pic.map(|p| format!("<img src=\"{p}\" alt=\"\" loading=\"lazy\">")).unwrap_or_default(),
        escape(&api::summary(&plain(&about)))
    );
    let headings = vec![Heading { level: 2, id: "start".into(), text: start.into() }, Heading { level: 2, id: "source".into(), text: source_text.into() }];
    let records = vec![Record { title: name.into(), url: format!("examples/{name}.html"), kind: "example".into(), summary: api::summary(&plain(&about)) }];
    Ok((Page { url: format!("examples/{name}.html"), title: name.into(), kind: "example".into(), body, headings, text: format!("{about}\n{code}"), records, translated: lang == Lang::En || german.is_some() }, card))
}

/// What an example shows: its first comment lines, as Markdown. Empty lines part paragraphs; lines indented by
/// four spaces more are code (a `Cargo.toml` piece, a command).
fn example_about(code: &str) -> String {
    let mut out = String::new();
    let mut in_code = false;
    for l in code.lines().take_while(|l| l.starts_with("//")) {
        let t = l.trim_start_matches('/').trim_start_matches('!');
        let t = t.strip_prefix(' ').unwrap_or(t);
        let is_code = t.starts_with("    ");
        if is_code != in_code {
            out.push_str(if is_code { "\n```text\n" } else { "```\n\n" });
            in_code = is_code;
        }
        out.push_str(if is_code { &t[4..] } else { t.trim_end() });
        out.push('\n');
    }
    if in_code {
        out.push_str("```\n");
    }
    out
}

/// The same comment as one line of text: what the German text's fingerprint is made of, and the summary.
fn example_flat(code: &str) -> String {
    code.lines().take_while(|l| l.starts_with("//")).map(|l| l.trim_start_matches('/').trim_start_matches('!').trim()).collect::<Vec<_>>().join(" ")
}

/// A source file (highlighted) or a folder (its files) of the repository.
fn source_page(lang: Lang, repo: &Path) -> R<Page> {
    let abs = root().join(repo);
    let url = source_url(repo).trim_start_matches("@/").to_string();
    let title = repo.to_string_lossy().into_owned();
    let body = if abs.is_dir() {
        let mut files: Vec<String> = std::fs::read_dir(&abs).map_err(|e| e.to_string())?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with('.') && n != "target").collect();
        files.sort();
        let list: String = files.iter().map(|f| format!("<li><code>{}</code></li>", escape(f))).collect();
        format!("<h1>{}</h1>\n<ul>{list}</ul>\n", escape(&title))
    } else {
        let text = std::fs::read_to_string(&abs).map_err(|e| format!("{}: {e}", abs.display()))?;
        let lang_of = match abs.extension().and_then(|e| e.to_str()) {
            Some("rs") => "rust",
            Some("s") => "asm",
            Some("toml") => "toml",
            _ => "text",
        };
        format!("<h1>{}</h1>\n<pre class=\"code\" data-lang=\"{lang_of}\"><code>{}</code></pre>\n", escape(&title), highlight::highlight(lang_of, text.trim_end()).unwrap_or_default())
    };
    let _ = lang;
    Ok(Page { url, title: title.clone(), kind: "source".into(), body, headings: Vec::new(), text: String::new(), records: Vec::new(), translated: true })
}

/// The navigation on the left.
fn navigation(lang: Lang, pages: &[Page], api: &api::Api) -> String {
    let mut n = String::new();
    n.push_str(&format!("<div class=\"nav-group\"><div class=\"nav-title\">{}</div><ul>", lang.t("guide")));
    for (p, _) in GUIDE {
        if let Some(page) = pages.iter().find(|x| x.url == *p) {
            let title = if page.url == "index.html" { lang.t("overview").to_string() } else { escape(&page.title) };
            n.push_str(&format!("<li><a href=\"@/{}\">{}</a></li>", page.url, title));
        }
    }
    n.push_str("</ul></div>\n");
    n.push_str(&format!("<div class=\"nav-group\"><div class=\"nav-title\">{}</div><ul>", lang.t("tools")));
    for p in pages.iter().filter(|p| p.kind == "tool") {
        n.push_str(&format!("<li><a href=\"@/{}\">{}</a></li>", p.url, escape(&p.title)));
    }
    n.push_str("</ul></div>\n");
    n.push_str(&format!("<div class=\"nav-group\"><div class=\"nav-title\"><a href=\"@/examples/index.html\">{}</a></div></div>\n", lang.t("examples")));
    n.push_str(&format!("<details class=\"nav-group\"><summary class=\"nav-title\">{}</summary><ul>", lang.t("effects")));
    for p in pages.iter().filter(|p| p.kind == "effect") {
        n.push_str(&format!("<li><a href=\"@/{}\">{}</a></li>", p.url, escape(&p.title)));
    }
    n.push_str("</ul></details>\n");
    n.push_str(&format!("<div class=\"nav-group\"><div class=\"nav-title\"><a href=\"@/api/index.html\">{}</a></div>", lang.t("api")));
    for c in &api.crates {
        let prefix = format!("api/{}/", c.name);
        let mut inner = String::new();
        let mut list: Vec<&Page> = pages.iter().filter(|p| p.url.starts_with(&prefix) && p.url != format!("{prefix}index.html")).collect();
        list.sort_by(|a, b| a.title.cmp(&b.title));
        for p in list {
            let short = p.title.strip_prefix(&format!("{}::", c.name)).unwrap_or(&p.title);
            inner.push_str(&format!("<li class=\"{}\"><a href=\"@/{}\">{}</a></li>", p.kind, p.url, escape(short)));
        }
        n.push_str(&format!("<details class=\"crate\" data-crate=\"{0}\"><summary><a href=\"@/{prefix}index.html\">{0}</a></summary><ul>{inner}</ul></details>", c.name));
    }
    n.push_str("</div>\n");
    n
}

/// The search index of one language, as a script: `window.SEARCH = [[title, url, kind, summary], …]`.
fn search_index(pages: &[Page]) -> String {
    let mut rows = Vec::new();
    for p in pages {
        for r in &p.records {
            rows.push(serde_json::json!([r.title, r.url, r.kind, r.summary]));
        }
    }
    // The words of the guide's pages, so that the search finds text, not only names.
    let mut texts = Vec::new();
    for p in pages.iter().filter(|p| matches!(p.kind.as_str(), "guide" | "effect" | "example" | "tool")) {
        let words: String = p.text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        texts.push(serde_json::json!([p.url, words]));
    }
    format!("window.SEARCH = {};\nwindow.SEARCH_TEXT = {};\n", serde_json::Value::Array(rows), serde_json::Value::Array(texts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprints_ignore_the_ends() {
        assert_eq!(fingerprint("text\n"), fingerprint("  text"));
        assert_ne!(fingerprint("text"), fingerprint("text."));
        assert_eq!(fingerprint("").len(), 16);
    }
}

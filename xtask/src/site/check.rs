//! The site's own check (ADR 0080): every link and picture of every page leads somewhere that exists,
//! and nothing is loaded from outside (the site must work offline from the installed folder).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The attribute values of `attr` in `html` (`href="…"`, `src="…"`).
fn attrs<'a>(html: &'a str, attr: &str) -> Vec<(usize, &'a str)> {
    let pat = format!(" {attr}=\"");
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(p) = html[from..].find(&pat) {
        let start = from + p + pat.len();
        let Some(len) = html[start..].find('"') else { break };
        out.push((from + p, &html[start..start + len]));
        from = start + len;
    }
    out
}

/// The ids of a page.
fn ids(html: &str) -> HashSet<String> {
    attrs(html, "id").into_iter().map(|(_, v)| v.to_string()).collect()
}

/// The tag a position is in: `<script`, `<link`, `<img`, `<a`.
fn tag_at(html: &str, pos: usize) -> &str {
    let open = html[..pos].rfind('<').unwrap_or(0);
    let end = html[open + 1..].find([' ', '>', '\n']).map_or(html.len(), |e| open + 1 + e);
    &html[open + 1..end]
}

fn unescape(s: &str) -> String {
    s.replace("&amp;", "&").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">")
}

/// Checks every `.html` under `root`; returns the problems.
pub fn check(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    collect(root, &mut files);
    let mut pages: HashMap<PathBuf, String> = HashMap::new();
    for f in &files {
        if f.extension().is_some_and(|x| x == "html") {
            if let Ok(t) = std::fs::read_to_string(f) {
                pages.insert(f.clone(), t);
            }
        }
    }
    let ids_of: HashMap<&PathBuf, HashSet<String>> = pages.iter().map(|(p, h)| (p, ids(h))).collect();
    let mut problems = Vec::new();
    let mut names: Vec<&PathBuf> = pages.keys().collect();
    names.sort();
    for page in names {
        let html = &pages[page];
        let rel = page.strip_prefix(root).unwrap_or(page).display().to_string();
        // An id twice on one page.
        let mut seen = HashSet::new();
        for (_, id) in attrs(html, "id") {
            if !seen.insert(id) {
                problems.push(format!("{rel}: the id \"{id}\" twice"));
            }
        }
        for attr in ["href", "src"] {
            for (pos, raw) in attrs(html, attr) {
                let v = unescape(raw);
                let tag = tag_at(html, pos);
                if v.starts_with("http://") || v.starts_with("https://") || v.starts_with("//") {
                    if tag != "a" {
                        problems.push(format!("{rel}: <{tag}> loads {v} from outside"));
                    }
                    continue;
                }
                if v.starts_with("mailto:") {
                    continue;
                }
                let (path, anchor) = match v.split_once('#') {
                    Some((p, a)) => (p, Some(a)),
                    None => (v.as_str(), None),
                };
                let target = if path.is_empty() { page.clone() } else { normalize(&page.parent().unwrap_or(root).join(path)) };
                if !target.exists() {
                    problems.push(format!("{rel}: {v} doesn't exist"));
                    continue;
                }
                if let Some(a) = anchor {
                    if a.is_empty() {
                        continue;
                    }
                    match ids_of.get(&target) {
                        Some(ids) if ids.contains(a) => {}
                        Some(_) => problems.push(format!("{rel}: {v}: no such place on that page")),
                        None => problems.push(format!("{rel}: {v}: an anchor on something that isn't a page")),
                    }
                }
            }
        }
        if html.contains("@/") {
            problems.push(format!("{rel}: a link that wasn't made relative (@/)"));
        }
    }
    problems
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            collect(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// `a/b/../c` → `a/c`, without asking the file system.
pub fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_broken_links_and_outside_loads() {
        let dir = std::env::temp_dir().join(format!("site-check-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("en/api")).unwrap();
        std::fs::write(dir.join("en/index.html"), "<a href=\"api/a.html#x\">a</a> <a href=\"api/a.html#nope\">b</a> <a href=\"gone.html\">c</a> <img src=\"https://x.y/p.png\"> <a href=\"https://ok.example/\">d</a>").unwrap();
        std::fs::write(dir.join("en/api/a.html"), "<h2 id=\"x\">X</h2><h3 id=\"x\">again</h3><a href=\"../index.html\">up</a>").unwrap();
        let mut p = check(&dir);
        p.sort();
        assert_eq!(
            p,
            [
                "en/api/a.html: the id \"x\" twice",
                "en/index.html: <img> loads https://x.y/p.png from outside",
                "en/index.html: api/a.html#nope: no such place on that page",
                "en/index.html: gone.html doesn't exist",
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

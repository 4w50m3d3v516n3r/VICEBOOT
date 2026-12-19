//! The frame around every page of the site (ADR 0080): the bar at the top (name, search, language,
//! light or dark), the navigation on the left, the page's contents on the right, and the footer.
//! Links in the page begin with `@/` (the language's root) and `@@/` (the site's root, for the shared
//! pictures and assets); here they become relative, so that the site works from any folder.

use super::markdown::{escape, Heading};

/// The two languages.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    De,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::De => "de",
        }
    }
    pub fn other(self) -> Lang {
        match self {
            Lang::En => Lang::De,
            Lang::De => Lang::En,
        }
    }
    /// The site's own words in this language.
    pub fn t(self, key: &str) -> &'static str {
        let (en, de) = match key {
            "sdk" => ("C64 SDK for Rust", "C64-SDK für Rust"),
            "search" => ("Search the docs (press /)", "Dokumentation durchsuchen (Taste /)"),
            "theme" => ("Light or dark", "Hell oder dunkel"),
            "other-lang" => ("Deutsch", "English"),
            "on-this-page" => ("On this page", "Auf dieser Seite"),
            "guide" => ("Guide", "Anleitung"),
            "overview" => ("Overview", "Überblick"),
            "tools" => ("Try it", "Ausprobieren"),
            "examples" => ("Examples", "Beispiele"),
            "effects" => ("Demo effects", "Demo-Effekte"),
            "api" => ("API reference", "API-Referenz"),
            "try" => ("Try it out", "Ausprobieren"),
            "not-translated" => (
                "This page isn't translated yet.",
                "Diese Seite ist noch nicht übersetzt: Sie sehen den englischen Text.",
            ),
            "footer" => (
                "The C64 SDK for Rust: MIT or Apache-2.0. Every sample on these pages is compiled by the SDK's tests, and every picture is taken by them from VICE.",
                "Das C64-SDK für Rust: MIT oder Apache-2.0. Jedes Beispiel auf diesen Seiten wird von den Tests des SDK übersetzt, und jedes Bild nehmen sie in VICE auf.",
            ),
            "menu" => ("Menu", "Menü"),
            _ => ("?", "?"),
        };
        if self == Lang::En { en } else { de }
    }
}

/// A page, ready for its frame.
pub struct Framed<'a> {
    pub lang: Lang,
    /// From the language's root: `api/c64_sys/vic/index.html`.
    pub url: &'a str,
    pub title: &'a str,
    /// A class for the body, by kind of page (`guide`, `api-module`, `example`, …).
    pub kind: &'a str,
    pub body: &'a str,
    pub headings: &'a [Heading],
    /// The navigation, with `@/` links.
    pub nav: &'a str,
    /// The page in the other language exists (it always does; a page that isn't translated shows
    /// the English text with a note).
    pub translated: bool,
}

/// `../` once for every folder of `url`.
pub fn up(url: &str) -> String {
    "../".repeat(url.matches('/').count())
}

/// The page in its frame.
/// The drawings for the places Markdown marked with `<!--diagram:name-->`.
fn diagrams(body: &str, lang: Lang) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(at) = rest.find("<!--diagram") {
        out.push_str(&rest[..at]);
        let after = &rest[at + "<!--diagram".len()..];
        let end = after.find("-->").unwrap_or(after.len());
        let what = &after[..end];
        // Markdown and the API pages only mark names that exist.
        if let Some(name) = what.strip_prefix(':') {
            // In Markdown, which writes the caption.
            out.push_str(&super::diagrams::named(name, lang).unwrap_or_default());
        } else if let Some(name) = what.strip_prefix("-figure:") {
            out.push_str(&format!(
                "<span class=\"dg-figure\" role=\"figure\">{}<span class=\"dg-caption\">{}</span></span>",
                super::diagrams::named(name, lang).unwrap_or_default(),
                escape(super::diagrams::caption(name, lang))
            ));
        }
        rest = after.get(end + 3..).unwrap_or("");
    }
    out.push_str(rest);
    out
}

pub fn frame(p: &Framed) -> String {
    let lang_root = up(p.url);
    let site_root = format!("{lang_root}../");
    let other = p.lang.other();
    let twin = format!("{site_root}{}/{}", other.code(), p.url);
    let toc: String = {
        let items: Vec<String> = p
            .headings
            .iter()
            .filter(|h| (2..=3).contains(&h.level))
            .map(|h| format!("<li class=\"l{}\"><a href=\"#{}\">{}</a></li>", h.level, escape(&h.id), escape(&h.text)))
            .collect();
        if items.len() < 2 {
            String::new()
        } else {
            format!("<aside class=\"toc\"><div class=\"toc-title\">{}</div><ul>{}</ul></aside>", p.lang.t("on-this-page"), items.join(""))
        }
    };
    let note = if p.translated { String::new() } else { format!("<p class=\"untranslated\">{}</p>\n", p.lang.t("not-translated")) };
    // The navigation marks this page.
    let here = format!("href=\"@/{}\"", p.url);
    let nav = p.nav.replace(&here, &format!("{here} aria-current=\"page\""));
    let html = format!(
        r##"<!DOCTYPE html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title} · {sdk}</title>
<link rel="stylesheet" href="@@/assets/site.css">
<link rel="icon" href="@@/assets/icon.svg" type="image/svg+xml">
<link rel="alternate" hreflang="{other}" href="{twin}">
<script>document.documentElement.dataset.theme = localStorage.getItem("c64sdk-theme") || (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light");</script>
</head>
<body class="page-{kind}" data-lang="{lang}" data-root="@/" data-site="@@/">
<header class="top">
  <button class="menu" aria-label="{menu}" aria-controls="side" aria-expanded="false"><span></span><span></span><span></span></button>
  <a class="brand" href="@/index.html"><span class="bars" aria-hidden="true"><i></i><i></i><i></i><i></i><i></i></span>{sdk}</a>
  <div class="search"><input id="search" type="search" placeholder="{search}" autocomplete="off" spellcheck="false" aria-label="{search}"><ol id="results" hidden></ol></div>
  <a class="lang" href="{twin}" hreflang="{other}" lang="{other}">{other_name}</a>
  <button class="theme" title="{theme}" aria-label="{theme}"></button>
</header>
<div class="layout">
<nav class="side" id="side">
{nav}
</nav>
<main>
{note}{body}
<footer>{footer}</footer>
</main>
{toc}
</div>
<script src="@@/assets/search-{lang}.js"></script>
<script src="@@/assets/site.js"></script>
{tools}</body>
</html>
"##,
        lang = p.lang.code(),
        tools = if p.body.contains("data-tool=") { "<script src=\"@@/assets/c64data.js\"></script>\n<script src=\"@@/assets/tools.js\"></script>\n" } else { "" },
        other = other.code(),
        other_name = p.lang.t("other-lang"),
        title = escape(p.title),
        sdk = p.lang.t("sdk"),
        search = p.lang.t("search"),
        theme = p.lang.t("theme"),
        menu = p.lang.t("menu"),
        footer = p.lang.t("footer"),
        kind = p.kind,
        body = diagrams(p.body, p.lang),
    );
    // `@@/` first: it begins with `@/`.
    html.replace("@@/", &site_root).replace("@/", &lang_root)
}

//! Markdown to HTML for the SDK's documentation site (ADR 0080): the subset these docs use, and
//! nothing that would have to be guessed.
//!
//! Blocks: ATX headings (`#` to `######`, with `{#id}` at the end an id of their own), paragraphs, fenced code (```` ``` ````, `~~~`), lists
//! (`-`, `*`, `+`, `1.`; nested by indentation), block quotes (`>`), tables (GitHub's pipes, with
//! alignment), rules (`---`, `***`), reference definitions (`[label]: url`), HTML comments (dropped:
//! the German texts keep their fingerprints in them).
//!
//! Inline: escapes, code spans, `*em*` / `_em_`, `**strong**` / `__strong__`, links (`[t](url)`,
//! `[t][label]`, `[label]`, rustdoc's `` [`path`] ``), images, `<https://…>`, bare `https://` links.
//!
//! Errors (returned, all of them): raw HTML outside code, an unclosed fence, a code block of a
//! language the highlighter doesn't know, a link the resolver can't place.

use std::collections::HashMap;

/// A heading of the page, for its table of contents and the search.
#[derive(Debug, Clone, PartialEq)]
pub struct Heading {
    pub level: u8,
    pub id: String,
    pub text: String,
}

/// What the renderer made.
#[derive(Debug, Default)]
pub struct Rendered {
    pub html: String,
    pub headings: Vec<Heading>,
    /// The words of the page, for the search: headings, text and code, without markup.
    pub text: String,
    pub errors: Vec<String>,
}

/// What the page around the Markdown knows.
pub struct Context<'a> {
    /// Where a link goes: `Some(url)` for a link the page can place (`` `vic::BORDER` ``, `sprites.md`,
    /// `#anchor`, `https://…`); `None` makes it an error.
    pub link: &'a dyn Fn(&str) -> Option<String>,
    /// Code to HTML: `(language, code)` → the inside of `<pre><code>`, or `None` for a language that
    /// isn't known.
    pub code: &'a dyn Fn(&str, &str) -> Option<String>,
    /// Added to every heading's level: 0 for a page, 2 for the docs of an entry on a module's page.
    pub shift: u8,
    /// Prepended to every heading's id, so that the entries of one page don't share ids.
    pub id_prefix: &'a str,
}

/// Renders `src`.
pub fn render(src: &str, cx: &Context) -> Rendered {
    let mut out = Rendered::default();
    let mut lines: Vec<&str> = Vec::new();
    let mut refs = HashMap::new();
    // HTML comments go, reference definitions are collected (not inside code).
    let mut fence: Option<String> = None;
    let mut comment = false;
    for l in src.lines() {
        let t = l.trim_start();
        if let Some(f) = &fence {
            if t.starts_with(f.as_str()) && t.trim_end().chars().all(|c| c == f.chars().next().unwrap()) {
                fence = None;
            }
            lines.push(l);
            continue;
        }
        if comment {
            if l.contains("-->") {
                comment = false;
            }
            continue;
        }
        if t.starts_with("<!--") {
            comment = !t.contains("-->");
            continue;
        }
        if let Some(f) = fence_open(t) {
            fence = Some(f.0);
            lines.push(l);
            continue;
        }
        if let Some((label, url)) = ref_def(t) {
            refs.insert(label.to_lowercase(), url);
            continue;
        }
        lines.push(l);
    }
    let mut r = Renderer { cx, refs, out: &mut out, ids: HashMap::new() };
    let html = r.blocks(&lines);
    out.html = html;
    out
}

/// ```` ``` ```` or `~~~` (3 or more) and the info string.
fn fence_open(t: &str) -> Option<(String, String)> {
    let c = t.chars().next()?;
    if c != '`' && c != '~' {
        return None;
    }
    let n = t.chars().take_while(|&x| x == c).count();
    if n < 3 {
        return None;
    }
    let info = t[n..].trim().to_string();
    if c == '`' && info.contains('`') {
        return None;
    }
    Some((c.to_string().repeat(n), info))
}

/// `[label]: url` (a reference definition).
fn ref_def(t: &str) -> Option<(String, String)> {
    let rest = t.strip_prefix('[')?;
    let end = rest.find("]:")?;
    let label = &rest[..end];
    if label.is_empty() || label.contains('[') {
        return None;
    }
    let url = rest[end + 2..].trim();
    if url.is_empty() || url.contains(' ') {
        return None;
    }
    Some((label.to_string(), url.trim_matches(|c| c == '<' || c == '>').to_string()))
}

struct Renderer<'a, 'b> {
    cx: &'a Context<'a>,
    refs: HashMap<String, String>,
    out: &'b mut Rendered,
    ids: HashMap<String, usize>,
}

/// A list marker: `(ordered, start number, width of marker and its space)`.
fn list_marker(t: &str) -> Option<(bool, u32, usize)> {
    let b = t.as_bytes();
    if b.len() >= 2 && matches!(b[0], b'-' | b'*' | b'+') && b[1] == b' ' {
        return Some((false, 0, 2));
    }
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    if (1..=9).contains(&digits) && b.len() > digits + 1 && matches!(b[digits], b'.' | b')') && b[digits + 1] == b' ' {
        return Some((true, t[..digits].parse().ok()?, digits + 2));
    }
    None
}

fn indent(l: &str) -> usize {
    l.len() - l.trim_start_matches(' ').len()
}

fn is_rule(t: &str) -> bool {
    let t = t.trim();
    let c = t.chars().next().unwrap_or(' ');
    matches!(c, '-' | '*' | '_') && t.chars().filter(|&x| x == c).count() >= 3 && t.chars().all(|x| x == c || x == ' ')
}

fn heading(t: &str) -> Option<(u8, &str)> {
    let n = t.chars().take_while(|&c| c == '#').count();
    if (1..=6).contains(&n) && (t.len() == n || t.as_bytes()[n] == b' ') {
        Some((n as u8, t[n..].trim().trim_end_matches('#').trim_end()))
    } else {
        None
    }
}

/// The cells of a table row.
fn cells(l: &str) -> Vec<String> {
    let t = l.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = t.strip_suffix('|').unwrap_or(t);
    // A `|` inside a code span or after `\` doesn't end the cell.
    let (mut cells, mut cur, mut code, mut esc) = (Vec::new(), String::new(), false, false);
    for c in t.chars() {
        if esc {
            if c != '|' {
                cur.push('\\');
            }
            cur.push(c);
            esc = false;
        } else if c == '\\' {
            esc = true;
        } else if c == '`' {
            code = !code;
            cur.push(c);
        } else if c == '|' && !code {
            cells.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    cells.push(cur.trim().to_string());
    cells
}

fn is_table_delim(l: &str) -> bool {
    let c = cells(l);
    !c.is_empty() && l.contains('-') && c.iter().all(|x| !x.is_empty() && x.trim_matches(':').chars().all(|y| y == '-') && x.contains('-'))
}

pub fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '&' => o.push_str("&amp;"),
            '"' => o.push_str("&quot;"),
            _ => o.push(c),
        }
    }
    o
}

/// A heading's id, as GitHub makes it: lower case, letters, digits, `-` and `_`; spaces become `-`.
pub fn slug(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            _ => None,
        })
        .collect()
}

impl Renderer<'_, '_> {
    fn blocks(&mut self, lines: &[&str]) -> String {
        let mut html = String::new();
        let mut i = 0;
        while i < lines.len() {
            let l = lines[i];
            let t = l.trim_start();
            if t.is_empty() {
                i += 1;
                continue;
            }
            if let Some((f, info)) = fence_open(t) {
                let ind = indent(l);
                let mut code = String::new();
                let mut j = i + 1;
                let mut closed = false;
                while j < lines.len() {
                    let c = lines[j];
                    let ct = c.trim_start();
                    if ct.starts_with(f.as_str()) && ct.trim_end().chars().all(|x| x == f.chars().next().unwrap()) {
                        closed = true;
                        break;
                    }
                    // The fence's own indentation comes off each line.
                    let cut = indent(c).min(ind);
                    code.push_str(&c[cut..]);
                    code.push('\n');
                    j += 1;
                }
                if !closed {
                    self.out.errors.push(format!("a code block that isn't closed: {}", t));
                }
                html.push_str(&self.code_block(&info, &code));
                i = j + 1;
                continue;
            }
            if let Some((level, text)) = heading(t) {
                html.push_str(&self.heading(level, text));
                i += 1;
                continue;
            }
            if is_rule(t) {
                html.push_str("<hr>\n");
                i += 1;
                continue;
            }
            if t.starts_with('>') {
                let mut inner = Vec::new();
                while i < lines.len() && lines[i].trim_start().starts_with('>') {
                    let x = lines[i].trim_start()[1..].strip_prefix(' ').unwrap_or(&lines[i].trim_start()[1..]);
                    inner.push(x);
                    i += 1;
                }
                let body = self.blocks(&inner);
                html.push_str(&format!("<blockquote>\n{body}</blockquote>\n"));
                continue;
            }
            if t.starts_with('|') && i + 1 < lines.len() && is_table_delim(lines[i + 1]) {
                let head = cells(t);
                let align: Vec<&str> = cells(lines[i + 1])
                    .iter()
                    .map(|c| match (c.starts_with(':'), c.ends_with(':')) {
                        (true, true) => " style=\"text-align:center\"",
                        (false, true) => " style=\"text-align:right\"",
                        _ => "",
                    })
                    .collect();
                html.push_str("<div class=\"table\"><table>\n");
                // `| | |`: a table without a head, for pictures beside their text.
                if head.iter().any(|c| !c.trim().is_empty()) {
                    html.push_str("<thead><tr>");
                    for (k, c) in head.iter().enumerate() {
                        html.push_str(&format!("<th{}>{}</th>", align.get(k).unwrap_or(&""), self.inline(c)));
                    }
                    html.push_str("</tr></thead>\n");
                }
                html.push_str("<tbody>\n");
                i += 2;
                while i < lines.len() && lines[i].trim_start().starts_with('|') {
                    html.push_str("<tr>");
                    for (k, c) in cells(lines[i]).iter().enumerate().take(head.len()) {
                        html.push_str(&format!("<td{}>{}</td>", align.get(k).unwrap_or(&""), self.inline(c)));
                    }
                    html.push_str("</tr>\n");
                    i += 1;
                }
                html.push_str("</tbody></table></div>\n");
                continue;
            }
            if let Some((ordered, start, _)) = list_marker(t) {
                i = self.list(lines, i, ordered, start, &mut html);
                continue;
            }
            // A paragraph: up to a blank line or the start of another block.
            let mut para = vec![t];
            i += 1;
            while i < lines.len() {
                let n = lines[i].trim_start();
                if n.is_empty() || heading(n).is_some() || fence_open(n).is_some() || n.starts_with('>') || is_rule(n) || (n.starts_with('|') && i + 1 < lines.len() && is_table_delim(lines[i + 1])) {
                    break;
                }
                if list_marker(n).is_some() && indent(lines[i]) < 4 {
                    break;
                }
                para.push(n);
                i += 1;
            }
            let text = para.join("\n");
            // A picture alone in its paragraph, not a diagram: a C64 screen, with its text below it.
            let alone = text.strip_prefix("![").and_then(|r| r.split_once("](")).filter(|(alt, rest)| {
                rest.ends_with(')') && !rest.starts_with("diagram:") && !alt.is_empty() && !rest.contains(char::is_whitespace)
            });
            if text.starts_with("![") && text.contains("](tool:") && text.ends_with(')') {
                // A tool is a block of its own.
                html.push_str(&self.inline(&text));
                html.push('\n');
                continue;
            }
            if let Some((alt, _)) = alone {
                let img = self.inline(&text);
                let moving = if img.contains("/pictures/anim/") { " moving" } else { "" };
                html.push_str(&format!("<figure class=\"screen{moving}\">{img}<figcaption>{}</figcaption></figure>\n", self.inline(alt)));
                continue;
            }
            html.push_str(&format!("<p>{}</p>\n", self.inline(&text)));
        }
        html
    }

    /// A list from line `i`; returns the line after it.
    fn list(&mut self, lines: &[&str], mut i: usize, ordered: bool, start: u32, html: &mut String) -> usize {
        let base = indent(lines[i]);
        let mut items: Vec<Vec<String>> = Vec::new();
        let mut loose = false;
        while i < lines.len() {
            let l = lines[i];
            let t = l.trim_start();
            match list_marker(t) {
                Some((o, _, w)) if indent(l) == base && o == ordered => {
                    let content = base + w;
                    let mut item = vec![t[w..].to_string()];
                    i += 1;
                    // The item's lines: indented to its content, or lazy paragraph lines, or blank ones
                    // that are followed by more of it.
                    while i < lines.len() {
                        let n = lines[i];
                        let nt = n.trim_start();
                        if nt.is_empty() {
                            let next = lines[i + 1..].iter().find(|x| !x.trim().is_empty());
                            match next {
                                Some(x) if indent(x) >= content => {
                                    item.push(String::new());
                                    i += 1;
                                    continue;
                                }
                                _ => break,
                            }
                        }
                        if indent(n) >= content {
                            item.push(n[content..].to_string());
                        } else if indent(n) > base && list_marker(nt).is_none() && fence_open(nt).is_none() {
                            item.push(nt.to_string());
                        } else if indent(n) <= base && (list_marker(nt).is_some() || heading(nt).is_some() || fence_open(nt).is_some() || nt.starts_with('|') || nt.starts_with('>')) {
                            break;
                        } else if indent(n) <= base && item.last().is_some_and(|x| !x.is_empty()) {
                            // A lazy continuation of the item's paragraph.
                            item.push(nt.to_string());
                        } else {
                            break;
                        }
                        i += 1;
                    }
                    // A blank line between two blocks of the item itself (not inside a deeper one)
                    // makes the list loose.
                    for (b, line) in item.iter().enumerate() {
                        if line.is_empty() && item[b + 1..].iter().find(|x| !x.is_empty()).is_some_and(|x| indent(x) == 0) {
                            loose = true;
                        }
                    }
                    items.push(item);
                    // A blank line between items makes the list loose.
                    if i < lines.len() && lines[i].trim().is_empty() {
                        let next = lines[i..].iter().position(|x| !x.trim().is_empty()).map(|k| i + k);
                        match next {
                            Some(k) if indent(lines[k]) == base && list_marker(lines[k].trim_start()).is_some_and(|m| m.0 == ordered) => {
                                loose = true;
                                i = k;
                            }
                            _ => break,
                        }
                    }
                }
                _ => break,
            }
        }
        let tag = if ordered { "ol" } else { "ul" };
        if ordered && start != 1 {
            html.push_str(&format!("<ol start=\"{start}\">\n"));
        } else {
            html.push_str(&format!("<{tag}>\n"));
        }
        for item in items {
            let refs: Vec<&str> = item.iter().map(String::as_str).collect();
            let mut body = self.blocks(&refs);
            if !loose {
                // A tight list: its first paragraph without <p>.
                if let Some(rest) = body.strip_prefix("<p>") {
                    if let Some(end) = rest.find("</p>\n") {
                        let after = &rest[end + 5..];
                        body = if after.is_empty() { rest[..end].to_string() } else { format!("{}\n{after}", &rest[..end]) };
                    }
                }
            }
            html.push_str(&format!("<li>{}</li>\n", body.trim_end()));
        }
        html.push_str(&format!("</{tag}>\n"));
        i
    }

    fn heading(&mut self, level: u8, text: &str) -> String {
        let level = (level + self.cx.shift).min(6);
        // `## Eigene Zeichen {#characters-of-your-own}`: an id of its own, so that a translated heading keeps the
        // English anchor, and every link into it works in both languages.
        let (text, own) = match text.trim_end().strip_suffix('}').and_then(|t| t.rsplit_once("{#")) {
            Some((t, id)) if !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') => (t.trim_end(), Some(id)),
            _ => (text, None),
        };
        let inner = self.inline(text);
        let plain = strip_tags(&inner);
        let base = format!("{}{}", self.cx.id_prefix, own.map_or_else(|| slug(&plain), str::to_string));
        let n = self.ids.entry(base.clone()).or_insert(0);
        let id = if *n == 0 { base.clone() } else { format!("{base}-{n}") };
        *n += 1;
        self.out.headings.push(Heading { level, id: id.clone(), text: plain.clone() });
        self.out.text.push_str(&plain);
        self.out.text.push('\n');
        format!("<h{level} id=\"{id}\"><a class=\"anchor\" href=\"#{id}\" aria-hidden=\"true\">#</a>{inner}</h{level}>\n")
    }

    fn code_block(&mut self, info: &str, code: &str) -> String {
        let words: Vec<&str> = info.split([',', ' ']).filter(|w| !w.is_empty()).collect();
        // rustdoc's words for a Rust block, and an empty info string, are Rust.
        let rustdoc = ["ignore", "no_run", "should_panic", "compile_fail", "rust", "edition2021", "edition2024", "test_harness"];
        let lang = match words.first() {
            None => "rust",
            Some(w) if rustdoc.contains(w) => "rust",
            Some(w) => w,
        };
        // A picture of what it draws (`cargo xtask c64 --doc-pictures`); the site check finds a missing one.
        let picture = (lang == "rust" && words.contains(&"picture")).then(|| super::picture_key(&code.lines().collect::<Vec<_>>()));
        let code = if lang == "rust" {
            // rustdoc's hidden lines: `# line` and a lone `#`; `##` keeps one `#`.
            code.lines()
                .filter(|l| {
                    let t = l.trim_start();
                    !(t == "#" || t.starts_with("# "))
                })
                .map(|l| if l.trim_start().starts_with("##") { l.replacen("##", "#", 1) } else { l.to_string() })
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            code.trim_end_matches('\n').to_string()
        };
        self.out.text.push_str(&code);
        self.out.text.push('\n');
        let inner = match (self.cx.code)(lang, &code) {
            Some(h) => h,
            None => {
                self.out.errors.push(format!("a code block in a language the site doesn't know: `{info}`"));
                escape(&code)
            }
        };
        let pre = format!("<pre class=\"code\" data-lang=\"{lang}\"><code>{inner}</code></pre>\n");
        match picture {
            Some(key) => format!("<div class=\"with-picture\">\n{pre}<img class=\"shot\" src=\"@@/pictures/doc/{key}.png\" alt=\"\" width=\"384\" height=\"272\" loading=\"lazy\">\n</div>\n"),
            None => pre,
        }
    }

    fn link_to(&mut self, target: &str) -> String {
        // A diagram the site draws (`diagrams.rs`), in the page's language.
        if let Some(name) = target.strip_prefix("diagram:") {
            if !super::diagrams::NAMES.contains(&name) {
                self.out.errors.push(format!("no such diagram: `{name}` (there are: {})", super::diagrams::NAMES.join(", ")));
            }
            return target.to_string();
        }
        // A page to try things out (`tools.rs`, `assets/tools.js`).
        if let Some(name) = target.strip_prefix("tool:") {
            if !super::tools::NAMES.contains(&name) {
                self.out.errors.push(format!("no such tool: `{name}` (there are: {})", super::tools::NAMES.join(", ")));
            }
            return target.to_string();
        }
        match (self.cx.link)(target) {
            Some(u) => u,
            None => {
                self.out.errors.push(format!("a link that goes nowhere: `{target}`"));
                "#".to_string()
            }
        }
    }

    /// Inline Markdown to HTML.
    fn inline(&mut self, s: &str) -> String {
        let html = self.inline_inner(s);
        self.out.text.push_str(&strip_tags(&html));
        self.out.text.push('\n');
        html
    }

    fn inline_inner(&mut self, s: &str) -> String {
        let c: Vec<char> = s.chars().collect();
        let mut o = String::new();
        let mut i = 0;
        while i < c.len() {
            let ch = c[i];
            // Escapes.
            if ch == '\\' && i + 1 < c.len() && c[i + 1].is_ascii_punctuation() {
                o.push_str(&escape(&c[i + 1].to_string()));
                i += 2;
                continue;
            }
            // Code spans.
            if ch == '`' {
                let n = run(&c, i, '`');
                if let Some(end) = find_run(&c, i + n, '`', n) {
                    let code: String = c[i + n..end].iter().collect();
                    let code = if code.starts_with(' ') && code.ends_with(' ') && code.trim() != "" { code[1..code.len() - 1].to_string() } else { code };
                    o.push_str(&format!("<code>{}</code>", escape(&code.replace('\n', " "))));
                    i = end + n;
                    continue;
                }
                o.push_str(&"`".repeat(n));
                i += n;
                continue;
            }
            // Images and links.
            if (ch == '!' && c.get(i + 1) == Some(&'[')) || ch == '[' {
                let img = ch == '!';
                let open = if img { i + 1 } else { i };
                if let Some(close) = matching(&c, open, '[', ']') {
                    let text: String = c[open + 1..close].iter().collect();
                    let after = close + 1;
                    // [text](url)
                    if c.get(after) == Some(&'(') {
                        if let Some(end) = matching(&c, after, '(', ')') {
                            let dest: String = c[after + 1..end].iter().collect();
                            let (url, title) = split_title(dest.trim());
                            let url = url.trim_matches(|x| x == '<' || x == '>');
                            let href = self.link_to(&strip_backticks(url));
                            o.push_str(&self.link_html(img, &text, &href, title.as_deref()));
                            i = end + 1;
                            continue;
                        }
                    }
                    // [text][label]
                    if c.get(after) == Some(&'[') {
                        if let Some(end) = matching(&c, after, '[', ']') {
                            let label: String = c[after + 1..end].iter().collect();
                            let label = if label.is_empty() { text.clone() } else { label };
                            let target = self.refs.get(&label.to_lowercase()).cloned().unwrap_or_else(|| strip_backticks(&label));
                            let href = self.link_to(&target);
                            o.push_str(&self.link_html(img, &text, &href, None));
                            i = end + 1;
                            continue;
                        }
                    }
                    // [label] alone: a reference, or rustdoc's [`path`].
                    let key = text.to_lowercase();
                    if let Some(target) = self.refs.get(&key).cloned() {
                        let href = self.link_to(&target);
                        o.push_str(&self.link_html(img, &text, &href, None));
                        i = after;
                        continue;
                    }
                    if !img && text.starts_with('`') && text.ends_with('`') && text.len() > 2 && !text[1..text.len() - 1].contains('`') {
                        let href = self.link_to(&strip_backticks(&text));
                        o.push_str(&self.link_html(false, &text, &href, None));
                        i = after;
                        continue;
                    }
                }
            }
            // <https://…>
            if ch == '<' {
                let rest: String = c[i + 1..].iter().collect();
                if (rest.starts_with("https://") || rest.starts_with("http://")) && rest.contains('>') {
                    let url = &rest[..rest.find('>').unwrap()];
                    if !url.contains(' ') {
                        o.push_str(&format!("<a href=\"{0}\">{0}</a>", escape(url)));
                        i += 2 + url.chars().count();
                        continue;
                    }
                }
            }
            // A bare https:// link.
            if ch == 'h' && (i == 0 || !c[i - 1].is_alphanumeric()) {
                let rest: String = c[i..].iter().collect();
                if rest.starts_with("https://") || rest.starts_with("http://") {
                    let mut url: String = rest.chars().take_while(|x| !x.is_whitespace() && *x != '<' && *x != ')').collect();
                    while url.ends_with(['.', ',', ';', ':', '!', '?']) {
                        url.pop();
                    }
                    o.push_str(&format!("<a href=\"{0}\">{0}</a>", escape(&url)));
                    i += url.chars().count();
                    continue;
                }
            }
            // Emphasis.
            if ch == '*' || ch == '_' {
                let n = run(&c, i, ch).min(2);
                let prev = if i == 0 { ' ' } else { c[i - 1] };
                let next = c.get(i + n).copied().unwrap_or(' ');
                let opens = !next.is_whitespace() && (ch == '*' || !prev.is_alphanumeric());
                if opens {
                    if let Some(end) = find_closer(&c, i + n, ch, n) {
                        let inner: String = c[i + n..end].iter().collect();
                        let tag = if n == 2 { "strong" } else { "em" };
                        let body = self.inline_inner(&inner);
                        o.push_str(&format!("<{tag}>{body}</{tag}>"));
                        i = end + n;
                        continue;
                    }
                }
                o.push_str(&ch.to_string().repeat(n));
                i += n;
                continue;
            }
            if ch == '<' {
                let next = c.get(i + 1).copied().unwrap_or(' ');
                if next.is_ascii_alphabetic() || next == '/' {
                    let rest: String = c[i..].iter().take(30).collect();
                    self.out.errors.push(format!("HTML isn't part of the docs' Markdown: {rest}"));
                }
            }
            o.push_str(&escape(&ch.to_string()));
            i += 1;
        }
        o
    }

    fn link_html(&mut self, img: bool, text: &str, href: &str, title: Option<&str>) -> String {
        let title = title.map(|t| format!(" title=\"{}\"", escape(t))).unwrap_or_default();
        if img {
            let alt = strip_tags(&self.inline_inner(text));
            if let Some(name) = href.strip_prefix("diagram:") {
                // The frame puts the drawing in, in the page's language (`layout::frame`).
                return format!("<span class=\"dg-figure\" role=\"figure\"><!--diagram:{name}--><span class=\"dg-caption\">{}</span></span>", escape(&alt));
            }
            if let Some(name) = href.strip_prefix("tool:") {
                // tools.js builds it; without scripts the caption says what would be there.
                return format!("<div class=\"tool\" data-tool=\"{name}\" role=\"region\" aria-label=\"{0}\"><noscript>{0}</noscript></div>", escape(&alt));
            }
            // An animation or a picture: both are <img>; the page's script pauses animations on request.
            return format!("<img src=\"{}\" alt=\"{}\"{title} loading=\"lazy\">", escape(href), escape(&alt));
        }
        let inner = self.inline_inner(text);
        let class = if href.starts_with("http://") || href.starts_with("https://") { " class=\"external\"" } else { "" };
        format!("<a href=\"{}\"{class}{title}>{inner}</a>", escape(href))
    }
}

fn run(c: &[char], i: usize, ch: char) -> usize {
    c[i..].iter().take_while(|&&x| x == ch).count()
}

/// The next run of exactly `n` `ch` from `i`.
fn find_run(c: &[char], mut i: usize, ch: char, n: usize) -> Option<usize> {
    while i < c.len() {
        if c[i] == ch {
            let m = run(c, i, ch);
            if m == n {
                return Some(i);
            }
            i += m;
        } else {
            i += 1;
        }
    }
    None
}

/// The closing run of `n` `ch` for emphasis: preceded by a non-space; for `_` not followed by a
/// letter; code spans are skipped.
fn find_closer(c: &[char], mut i: usize, ch: char, n: usize) -> Option<usize> {
    while i < c.len() {
        if c[i] == '`' {
            let m = run(c, i, '`');
            i = find_run(c, i + m, '`', m).map_or(i + m, |e| e + m);
            continue;
        }
        if c[i] == '\\' {
            i += 2;
            continue;
        }
        if c[i] == ch {
            let m = run(c, i, ch);
            let prev = c[i - 1];
            let next = c.get(i + m).copied().unwrap_or(' ');
            if m >= n && !prev.is_whitespace() && (ch == '*' || !next.is_alphanumeric()) {
                // `***` closing `*`: the last one closes; `**` inside `*…*` is strong, skip it.
                if m == n || (n == 1 && m == 3) {
                    return Some(if m == 3 { i + 2 } else { i });
                }
                if n == 2 && m == 3 {
                    return Some(i);
                }
            }
            i += m;
            continue;
        }
        i += 1;
    }
    None
}

/// The bracket closing the one at `open`, counting nested pairs and skipping code spans.
fn matching(c: &[char], open: usize, o: char, cl: char) -> Option<usize> {
    let mut depth = 0;
    let mut i = open;
    while i < c.len() {
        match c[i] {
            '\\' => i += 1,
            '`' => {
                let m = run(c, i, '`');
                if let Some(e) = find_run(c, i + m, '`', m) {
                    i = e + m;
                    continue;
                }
                i += m;
                continue;
            }
            x if x == o => depth += 1,
            x if x == cl => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn split_title(d: &str) -> (String, Option<String>) {
    if let Some(p) = d.find(" \"") {
        if d.ends_with('"') {
            return (d[..p].to_string(), Some(d[p + 2..d.len() - 1].to_string()));
        }
    }
    (d.to_string(), None)
}

fn strip_backticks(s: &str) -> String {
    s.trim_matches('`').to_string()
}

/// The text of some HTML: tags removed, the five entities back.
pub fn strip_tags(h: &str) -> String {
    let mut o = String::new();
    let mut tag = false;
    for c in h.chars() {
        match c {
            '<' => tag = true,
            '>' if tag => tag = false,
            _ if !tag => o.push(c),
            _ => {}
        }
    }
    o.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn md(s: &str) -> Rendered {
        let link = |t: &str| -> Option<String> {
            match t {
                "vic::BORDER" => Some("api/vic.html#BORDER".into()),
                "x.md" => Some("x.html".into()),
                t if t.starts_with("http") || t.starts_with('#') => Some(t.into()),
                _ => None,
            }
        };
        let code = |lang: &str, c: &str| -> Option<String> { (lang == "rust" || lang == "text").then(|| format!("[{lang}]{}", escape(c))) };
        render(s, &Context { link: &link, code: &code, shift: 0, id_prefix: "" })
    }

    #[test]
    fn paragraphs_headings_and_ids() {
        let r = md("# A title\n\nSome *text* and **more**.\n\n## A title\n");
        assert_eq!(r.html, "<h1 id=\"a-title\"><a class=\"anchor\" href=\"#a-title\" aria-hidden=\"true\">#</a>A title</h1>\n<p>Some <em>text</em> and <strong>more</strong>.</p>\n<h2 id=\"a-title-1\"><a class=\"anchor\" href=\"#a-title-1\" aria-hidden=\"true\">#</a>A title</h2>\n");
        assert_eq!(r.headings.len(), 2);
        assert!(r.errors.is_empty());
    }

    #[test]
    fn headings_with_their_own_id() {
        let r = md("## Eigene Zeichen {#characters-of-your-own}\n\n## Not {#an id}\n");
        assert!(r.html.starts_with("<h2 id=\"characters-of-your-own\"><a class=\"anchor\" href=\"#characters-of-your-own\" aria-hidden=\"true\">#</a>Eigene Zeichen</h2>"), "{}", r.html);
        assert_eq!(r.headings[0].text, "Eigene Zeichen");
        assert_eq!(r.headings[1].id, "not-an-id");
    }

    #[test]
    fn code_spans_and_underscores_in_words() {
        let r = md("`a < b` and snake_case_name and _em_ and 2 * 3 * 4");
        assert_eq!(r.html, "<p><code>a &lt; b</code> and snake_case_name and <em>em</em> and 2 * 3 * 4</p>\n");
    }

    #[test]
    fn links_of_every_kind() {
        let r = md("[`vic::BORDER`] and [the border](`vic::BORDER`) and [x](x.md) and [r][lbl] and <https://a.b/c> and https://d.e/f.\n\n[lbl]: https://g.h/");
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert!(r.html.contains("<a href=\"api/vic.html#BORDER\"><code>vic::BORDER</code></a>"));
        assert!(r.html.contains("<a href=\"api/vic.html#BORDER\">the border</a>"));
        assert!(r.html.contains("<a href=\"x.html\">x</a>"));
        assert!(r.html.contains("<a href=\"https://g.h/\" class=\"external\">r</a>"));
        assert!(r.html.contains("<a href=\"https://a.b/c\">https://a.b/c</a>"));
        assert!(r.html.contains("<a href=\"https://d.e/f\">https://d.e/f</a>."));
        let r = md("[`nowhere`]");
        assert_eq!(r.errors.len(), 1);
    }

    #[test]
    fn lists_tight_loose_and_nested() {
        let r = md("- one\n- two\n  - inner\n- three\n");
        assert_eq!(r.html, "<ul>\n<li>one</li>\n<li>two\n<ul>\n<li>inner</li>\n</ul></li>\n<li>three</li>\n</ul>\n");
        let r = md("1. a\n\n2. b\n");
        assert_eq!(r.html, "<ol>\n<li><p>a</p></li>\n<li><p>b</p></li>\n</ol>\n");
        let r = md("3. a\n   more of a\n4. b\n");
        assert_eq!(r.html, "<ol start=\"3\">\n<li>a\nmore of a</li>\n<li>b</li>\n</ol>\n");
    }

    #[test]
    fn code_blocks_hide_rustdoc_lines() {
        let r = md("```ignore\n# use x;\nlet a = 1;\n## not hidden\n```\n\n```text\nplain\n```\n");
        assert_eq!(r.html, "<pre class=\"code\" data-lang=\"rust\"><code>[rust]let a = 1;\n# not hidden</code></pre>\n<pre class=\"code\" data-lang=\"text\"><code>[text]plain</code></pre>\n");
        let r = md("```cobol\nx\n```\n");
        assert_eq!(r.errors.len(), 1);
        let r = md("```\nopen\n");
        assert_eq!(r.errors.len(), 1);
    }

    #[test]
    fn code_in_a_list_item() {
        let r = md("1. Do this:\n\n   ```text\n   x\n   ```\n2. Then\n");
        assert!(r.html.contains("<li><p>Do this:</p>\n<pre class=\"code\" data-lang=\"text\"><code>[text]x</code></pre></li>"), "{}", r.html);
    }

    #[test]
    fn tables_with_alignment_and_pipes_in_code() {
        let r = md("| a | b |\n|---|--:|\n| `x|y` | 2 |\n");
        assert_eq!(r.html, "<div class=\"table\"><table>\n<thead><tr><th>a</th><th style=\"text-align:right\">b</th></tr></thead>\n<tbody>\n<tr><td><code>x|y</code></td><td style=\"text-align:right\">2</td></tr>\n</tbody></table></div>\n");
    }

    #[test]
    fn html_is_an_error_comments_are_dropped() {
        assert_eq!(md("<div>x</div>").errors.len(), 2);
        let r = md("<!-- en: 1234 -->\ntext\n<!--\nmore\n-->\n");
        assert_eq!(r.html, "<p>text</p>\n");
        assert!(r.errors.is_empty());
    }

    #[test]
    fn shift_and_prefix() {
        let link = |_: &str| -> Option<String> { None };
        let code = |_: &str, c: &str| -> Option<String> { Some(c.into()) };
        let r = render("# Examples", &Context { link: &link, code: &code, shift: 2, id_prefix: "fn.start-" });
        assert_eq!(r.html, "<h3 id=\"fn.start-examples\"><a class=\"anchor\" href=\"#fn.start-examples\" aria-hidden=\"true\">#</a>Examples</h3>\n");
    }

    #[test]
    fn blockquote_and_rule() {
        let r = md("> **Note:** this\n> too\n\n---\n");
        assert_eq!(r.html, "<blockquote>\n<p><strong>Note:</strong> this\ntoo</p>\n</blockquote>\n<hr>\n");
    }

    #[test]
    fn a_picture_alone_is_a_screen() {
        let link = |t: &str| -> Option<String> { Some(if t == "swarm.png" { "@@/pictures/anim/swarm.png".into() } else { t.into() }) };
        let code = |_: &str, c: &str| -> Option<String> { Some(c.into()) };
        let r = render("![32 balls](swarm.png)\n", &Context { link: &link, code: &code, shift: 0, id_prefix: "" });
        assert_eq!(r.html, "<figure class=\"screen moving\"><img src=\"@@/pictures/anim/swarm.png\" alt=\"32 balls\" loading=\"lazy\"><figcaption>32 balls</figcaption></figure>\n");
        // Beside text, or without a text of its own, it stays in its paragraph.
        let r = render("See ![x](a.png) here\n\n![](a.png)\n", &Context { link: &link, code: &code, shift: 0, id_prefix: "" });
        assert_eq!(r.html, "<p>See <img src=\"a.png\" alt=\"x\" loading=\"lazy\"> here</p>\n<p><img src=\"a.png\" alt=\"\" loading=\"lazy\"></p>\n");
    }

    #[test]
    fn tools() {
        let r = md("![The sprite editor](tool:sprite-editor)\n");
        assert_eq!(r.html, "<div class=\"tool\" data-tool=\"sprite-editor\" role=\"region\" aria-label=\"The sprite editor\"><noscript>The sprite editor</noscript></div>\n");
        assert!(r.errors.is_empty());
        assert_eq!(md("![x](tool:nothing)\n").errors.len(), 1);
    }

    #[test]
    fn diagrams() {
        let r = md("![The *colours*](diagram:palette)\n");
        assert_eq!(r.html, "<p><span class=\"dg-figure\" role=\"figure\"><!--diagram:palette--><span class=\"dg-caption\">The colours</span></span></p>\n");
        assert!(r.errors.is_empty());
        let r = md("![x](diagram:nothing)\n");
        assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
    }
}

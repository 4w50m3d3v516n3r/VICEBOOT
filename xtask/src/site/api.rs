//! The API reference of the SDK's crates, made from rustdoc's JSON (ADR 0080).
//!
//! Pages: one per module (its functions, constants, macros and type aliases on the page itself,
//! each with its docs; its types listed) and one per struct, enum and trait (fields, variants,
//! methods, associated constants, the traits it implements). URLs are relative to the language's
//! root and begin with `@/`; the layout makes them relative to each page.
//!
//! Every entry gets a key, its path (`c64_sys::vic::set_sprite_pos`, `c64_sys::vic::Sprites::S0`):
//! the German texts are found by it.

use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use super::markdown::{self, escape, Heading};

/// The rustdoc JSON format this module reads. rustdoc's format changes between nightlies; a new
/// one must be looked at, not guessed.
pub const FORMAT_VERSION: u64 = 61;

/// One crate's JSON.
pub struct Krate {
    pub name: String,
    json: Value,
}

impl Krate {
    pub fn load(file: &Path) -> Result<Krate, String> {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let json: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
        let v = json["format_version"].as_u64().unwrap_or(0);
        if v != FORMAT_VERSION {
            return Err(format!("{}: rustdoc JSON format {v}, the site reads {FORMAT_VERSION} (xtask/src/site/api.rs)", file.display()));
        }
        let root = &json["index"][json["root"].to_string()];
        let name = root["name"].as_str().ok_or("no root module")?.to_string();
        Ok(Krate { name, json })
    }

    fn index(&self) -> &Map<String, Value> {
        self.json["index"].as_object().expect("index")
    }

    fn item(&self, id: &Value) -> Option<&Value> {
        self.index().get(&id_key(id))
    }
}

fn id_key(id: &Value) -> String {
    match id {
        Value::String(s) => s.clone(),
        v => v.to_string(),
    }
}

/// The kind of an item: the one key of its `inner`.
fn kind(i: &Value) -> &str {
    i["inner"].as_object().and_then(|o| o.keys().next()).map_or("", String::as_str)
}

fn name(i: &Value) -> &str {
    i["name"].as_str().unwrap_or("")
}

/// `#[doc(hidden)]`: not part of the documented API (the JSON is made with
/// `--document-hidden-items`, so that what a `#[doc(inline)]` re-export shows is in it).
fn hidden(i: &Value) -> bool {
    i["attrs"].as_array().into_iter().flatten().any(|a| a["other"].as_str().is_some_and(|s| s.contains("doc(hidden)")))
}

fn inline(i: &Value) -> bool {
    i["attrs"].as_array().into_iter().flatten().any(|a| a["other"].as_str().is_some_and(|s| s.contains("doc(inline)")))
}

fn docs(i: &Value) -> &str {
    i["docs"].as_str().unwrap_or("")
}

fn ids(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

/// A page of the reference.
pub struct Page {
    /// From the language's root: `api/c64_sys/vic/index.html`.
    pub url: String,
    pub title: String,
    /// `module`, `struct`, `enum`, `trait`.
    pub kind: &'static str,
    pub body: String,
    pub headings: Vec<Heading>,
    pub text: String,
    /// The first sentence of the docs, for lists and the search.
    pub summary: String,
    pub errors: Vec<String>,
    /// The entries on the page, for the search: (name, anchor, kind, summary in Markdown).
    pub records: Vec<(String, String, String, String)>,
}

/// An entry of the API: where it is, and its key.
#[derive(Clone)]
struct Place {
    url: String,
    key: String,
}

/// Translations: an entry's key → its text in the other language (Markdown). Missing keys fall
/// back to the English docs.
pub type Texts = HashMap<String, String>;

/// The whole reference.
pub struct Api {
    pub crates: Vec<Krate>,
    /// (crate, id) → place.
    by_id: HashMap<(String, String), Place>,
    /// "crate::path::Name" → place, for items of other crates (through `paths`).
    by_path: HashMap<String, Place>,
    /// Items that bitflags! makes (their methods are the same for every flag type).
    bitflags_impls: HashSet<(String, String)>,
    /// Re-exports: "crate::module::name" → the path it leads to.
    uses: HashMap<String, String>,
}

/// Where a link to an entry of `core` goes on doc.rust-lang.org.
fn core_url(path: &[String], kind: &str) -> Option<String> {
    let (last, dirs) = path.split_last()?;
    let prefix = match kind {
        "struct" => "struct",
        "enum" => "enum",
        "trait" => "trait",
        "function" => "fn",
        "macro" => "macro",
        "constant" => "constant",
        "type_alias" => "type",
        "primitive" => "primitive",
        "module" => return Some(format!("https://doc.rust-lang.org/{}/index.html", path.join("/"))),
        _ => return None,
    };
    Some(format!("https://doc.rust-lang.org/{}/{prefix}.{last}.html", dirs.join("/")))
}

/// Where each item of a crate is shown. An item gets one home: the module that has it, or, for an
/// item of a private module, the shallowest module that re-exports it (rustdoc's JSON lists those
/// only as `use`). Other re-exports are links to that home.
struct Layout {
    /// The modules, the crate first: (id, path).
    modules: Vec<(Value, Vec<String>)>,
    /// A module's path ("c64_fx") → its items: (id, the name it shows).
    members: HashMap<String, Vec<(Value, String)>>,
    /// A module's path → its `use` items that are shown elsewhere or come from other crates.
    reexports: HashMap<String, Vec<Value>>,
}

fn layout(k: &Krate) -> Layout {
    let root = k.json["root"].clone();
    let mut modules = vec![(root, vec![k.name.clone()])];
    let mut members: HashMap<String, Vec<(Value, String)>> = HashMap::new();
    let mut homes: HashSet<String> = HashSet::new();
    let mut pending: Vec<(Vec<String>, Value)> = Vec::new();
    let mut next = 0;
    loop {
        // The modules as they are, shallowest first.
        while next < modules.len() {
            let (mid, path) = modules[next].clone();
            next += 1;
            homes.insert(id_key(&mid));
            let Some(m) = k.item(&mid) else { continue };
            for child in ids(&m["inner"]["module"]["items"]) {
                let Some(c) = k.item(&child) else { continue };
                if kind(c) == "use" {
                    pending.push((path.clone(), child));
                } else if !hidden(c) && homes.insert(id_key(&child)) {
                    if kind(c) == "module" {
                        let mut p = path.clone();
                        p.push(name(c).to_string());
                        modules.push((child, p));
                    } else {
                        members.entry(path.join("::")).or_default().push((child, name(c).to_string()));
                    }
                }
            }
        }
        // Re-exports of items that have no home yet: they live where they are re-exported.
        let mut progressed = false;
        for (path, uid) in &pending {
            let use_item = k.item(uid).expect("use");
            let u = &use_item["inner"]["use"];
            let target = &u["id"];
            let shown = u["name"].as_str().unwrap_or("").to_string();
            let Some(t) = (if target.is_null() { None } else { k.item(target) }) else { continue };
            if t["crate_id"].as_u64() != Some(0) || homes.contains(&id_key(target)) || hidden(use_item) || (hidden(t) && !inline(use_item)) {
                continue;
            }
            homes.insert(id_key(target));
            progressed = true;
            if kind(t) == "module" {
                let mut p = path.clone();
                p.push(shown);
                modules.push((target.clone(), p));
            } else {
                members.entry(path.join("::")).or_default().push((target.clone(), shown));
            }
        }
        if !progressed {
            break;
        }
    }
    // What is left are links to a home elsewhere, or to another crate.
    let mut reexports: HashMap<String, Vec<Value>> = HashMap::new();
    for (path, uid) in pending {
        if hidden(k.item(&uid).expect("use")) {
            continue;
        }
        let u = &k.item(&uid).expect("use")["inner"]["use"];
        let target = &u["id"];
        let placed_here = members.get(&path.join("::")).is_some_and(|m| m.iter().any(|(id, _)| id_key(id) == id_key(target)))
            || modules.iter().any(|(id, p)| id_key(id) == id_key(target) && p[..p.len() - 1] == path[..]);
        if !placed_here {
            reexports.entry(path.join("::")).or_default().push(uid);
        }
    }
    Layout { modules, members, reexports }
}

impl Api {
    /// Reads every crate's JSON from `dir` (`<crate>.json`).
    pub fn load(dir: &Path, crates: &[String]) -> Result<Api, String> {
        let mut list = Vec::new();
        for c in crates {
            list.push(Krate::load(&dir.join(format!("{c}.json")))?);
        }
        let mut api = Api { crates: list, by_id: HashMap::new(), by_path: HashMap::new(), bitflags_impls: HashSet::new(), uses: HashMap::new() };
        api.place_all(&source_lines);
        Ok(api)
    }

    /// Gives every entry its URL and key.
    fn place_all(&mut self, source: &dyn Fn(&str, usize) -> Option<String>) {
        let mut by_id = HashMap::new();
        let mut by_path = HashMap::new();
        let mut bitflags = HashSet::new();
        for k in &self.crates {
            let lay = layout(k);
            for (id, path) in &lay.modules {
                let dir = format!("api/{}", path.join("/"));
                let key = path.join("::");
                by_id.insert((k.name.clone(), id_key(id)), Place { url: format!("@/{dir}/index.html"), key: key.clone() });
                by_path.insert(key.clone(), Place { url: format!("@/{dir}/index.html"), key: key.clone() });
                for (child, n) in lay.members.get(&key).into_iter().flatten() {
                    let Some(c) = k.item(child) else { continue };
                    let ck = format!("{key}::{n}");
                    let place = match kind(c) {
                        "struct" | "enum" | "trait" | "union" => {
                            let page = format!("@/{dir}/{}.{n}.html", kind(c));
                            // Its parts: fields, variants, impl items, trait items.
                            let inner = &c["inner"][kind(c)];
                            let mut parts: Vec<(Value, String)> = Vec::new();
                            for f in ids(&inner["kind"]["plain"]["fields"]).into_iter().chain(ids(&inner["kind"]["tuple"]).into_iter().filter(|v| !v.is_null())) {
                                parts.push((f, "field".into()));
                            }
                            for v in ids(&inner["variants"]) {
                                parts.push((v, "variant".into()));
                            }
                            for t in ids(&inner["items"]) {
                                parts.push((t, "method".into()));
                            }
                            for im in ids(&inner["impls"]) {
                                let Some(i) = k.item(&im) else { continue };
                                let imp = &i["inner"]["impl"];
                                if imp["is_synthetic"].as_bool() == Some(true) || !imp["blanket_impl"].is_null() || !imp["trait"].is_null() {
                                    continue;
                                }
                                let (file, line) = span(i);
                                if source(file, line).is_some_and(|l| l.trim_start().starts_with("bitflags!")) {
                                    bitflags.insert((k.name.clone(), id_key(&im)));
                                }
                                for x in ids(&imp["items"]) {
                                    parts.push((x, "method".into()));
                                }
                            }
                            for (pid, pk) in parts {
                                let Some(p) = k.item(&pid).filter(|p| !hidden(p)) else { continue };
                                let anchor = match (pk.as_str(), kind(p)) {
                                    (_, "assoc_const") => "const",
                                    (_, "assoc_type") => "type",
                                    ("field", _) => "field",
                                    ("variant", _) => "variant",
                                    _ => "method",
                                };
                                let member = Place { url: format!("{page}#{anchor}.{}", name(p)), key: format!("{ck}::{}", name(p)) };
                                // For guide links such as `Actor::touches` (trait impls aren't among the parts).
                                by_path.entry(member.key.clone()).or_insert_with(|| member.clone());
                                by_id.insert((k.name.clone(), id_key(&pid)), member);
                            }
                            Place { url: page, key: ck.clone() }
                        }
                        other => {
                            let short = short_kind(other);
                            // A macro may share its name with a function (`c64_mem::prepare` and `prepare!`):
                            // its key ends in `!`, so that each has its own German text.
                            let key = if other == "macro" { format!("{ck}!") } else { ck.clone() };
                            Place { url: format!("@/{dir}/index.html#{short}.{n}"), key }
                        }
                    };
                    by_path.insert(ck.clone(), place.clone());
                    by_id.insert((k.name.clone(), id_key(child)), place);
                }
            }
            // The paths other crates use for these items (rustdoc's `paths`, the same in every crate).
            for (id, p) in k.json["paths"].as_object().into_iter().flatten() {
                if p["crate_id"].as_u64() != Some(0) {
                    continue;
                }
                let path: Vec<&str> = p["path"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                if let Some(place) = by_id.get(&(k.name.clone(), id.clone())) {
                    by_path.entry(path.join("::")).or_insert_with(|| place.clone());
                }
            }
        }
        self.by_id = by_id;
        self.by_path = by_path;
        self.bitflags_impls = bitflags;
        // The re-exports of every module, for the guide's links (`link_path`).
        for k in &self.crates {
            for (id, p) in k.json["paths"].as_object().into_iter().flatten() {
                if p["crate_id"].as_u64() != Some(0) || p["kind"].as_str() != Some("module") {
                    continue;
                }
                let module: Vec<&str> = p["path"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                let Some(m) = k.json["index"].get(id) else { continue };
                for child in m["inner"]["module"]["items"].as_array().into_iter().flatten() {
                    let Some(u) = k.item(child).filter(|i| kind(i) == "use") else { continue };
                    let u = &u["inner"]["use"];
                    if u["is_glob"].as_bool() == Some(true) {
                        continue;
                    }
                    let (Some(name), Some(source)) = (u["name"].as_str(), u["source"].as_str()) else { continue };
                    let source = match source.strip_prefix("crate::") {
                        Some(rest) => format!("{}::{rest}", k.name),
                        None => source.to_string(),
                    };
                    self.uses.insert(format!("{}::{name}", module.join("::")), source);
                }
            }
        }
    }

    /// The URL of an entry named by a Rust path as a program writes it: `vic::BORDER`, `mem::claim`,
    /// `Canvas::disc`, `c64_fx::Fli`, `mem::prepare!`. Tried as written, then from `c64`, then from its
    /// prelude, following re-exports.
    pub fn link_path(&self, p: &str) -> Option<String> {
        let p = p.trim().trim_end_matches("()").trim_end_matches('!');
        if p.is_empty() || !p.chars().all(|c| c.is_alphanumeric() || c == '_' || c == ':') {
            return None;
        }
        [p.to_string(), format!("c64::{p}"), format!("c64::prelude::{p}")].iter().find_map(|q| self.follow(q, 0))
    }

    fn follow(&self, p: &str, depth: u32) -> Option<String> {
        if depth > 8 {
            return None;
        }
        if let Some(pl) = self.by_path.get(p) {
            return Some(pl.url.clone());
        }
        let segs: Vec<&str> = p.split("::").collect();
        for k in (1..=segs.len()).rev() {
            if let Some(src) = self.uses.get(&segs[..k].join("::")) {
                let rest = &segs[k..];
                let next = if rest.is_empty() { src.clone() } else { format!("{src}::{}", rest.join("::")) };
                return self.follow(&next, depth + 1);
            }
        }
        None
    }

    /// The URL of item `id` as crate `k` names it, through its own index or its `paths`.
    fn url_of(&self, k: &Krate, id: &Value) -> Option<String> {
        if let Some(p) = self.by_id.get(&(k.name.clone(), id_key(id))) {
            return Some(p.url.clone());
        }
        // A link to a re-export goes where it leads.
        if let Some(u) = k.item(id).filter(|i| kind(i) == "use") {
            let target = &u["inner"]["use"]["id"];
            if !target.is_null() && id_key(target) != id_key(id) {
                return self.url_of(k, target);
            }
        }
        let p = &k.json["paths"][id_key(id)];
        let path: Vec<String> = p["path"].as_array()?.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
        let joined = path.join("::");
        if let Some(pl) = self.by_path.get(&joined) {
            return Some(pl.url.clone());
        }
        let krate = path.first()?;
        if ["core", "alloc", "std"].contains(&krate.as_str()) {
            return core_url(&path, p["kind"].as_str().unwrap_or(""));
        }
        // A method, constant, variant or field: on its type's page (`paths` has the type).
        let (last, parent) = path.split_last()?;
        let page = self.by_path.get(&parent.join("::")).filter(|p| !p.url.contains('#'))?;
        let anchor = match p["kind"].as_str() {
            Some("assoc_const") => "const",
            Some("assoc_type") => "type",
            Some("variant") => "variant",
            Some("struct_field") => "field",
            _ => "method",
        };
        Some(format!("{}#{anchor}.{last}", page.url))
    }

    /// Whether item `id` of crate `krate` is shown on the site (the check of the samples asks).
    pub fn placed(&self, krate: &str, id: &str) -> bool {
        self.by_id.contains_key(&(krate.to_string(), id.to_string()))
    }

    /// The pages of the whole reference; `texts` replaces the docs of the entries it has.
    pub fn pages(&self, texts: &Texts) -> Vec<Page> {
        let mut pages = Vec::new();
        for k in &self.crates {
            let lay = layout(k);
            for (id, path) in &lay.modules {
                let Some(m) = k.item(id) else { continue };
                let key = path.join("::");
                let members: Vec<(&Value, &str)> = lay.members.get(&key).into_iter().flatten().filter_map(|(c, n)| k.item(c).map(|i| (i, n.as_str()))).collect();
                for (c, n) in &members {
                    if matches!(kind(c), "struct" | "enum" | "trait" | "union") {
                        pages.push(self.type_page(k, c, n, path, texts));
                    }
                }
                let submodules: Vec<(&Value, &str)> = lay.modules.iter().filter(|(_, p)| p.len() == path.len() + 1 && p[..path.len()] == path[..]).filter_map(|(i, p)| k.item(i).map(|x| (x, p.last().unwrap().as_str()))).collect();
                let reexports: Vec<&Value> = lay.reexports.get(&key).into_iter().flatten().filter_map(|u| k.item(u)).collect();
                pages.push(self.module_page(k, m, path, &members, &submodules, &reexports, texts));
            }
        }
        pages.sort_by(|a, b| a.url.cmp(&b.url));
        pages
    }

    /// Markdown docs to HTML, with the entry's links.
    fn render_docs(&self, k: &Krate, item: &Value, text: &str, shift: u8, prefix: &str, out: &mut Page) -> String {
        let links = item["links"].as_object().cloned().unwrap_or_default();
        let link = |t: &str| -> Option<String> {
            if t.starts_with("http://") || t.starts_with("https://") || t.starts_with('#') {
                return Some(t.to_string());
            }
            let id = links.get(t).or_else(|| links.get(&format!("`{t}`")))?;
            self.url_of(k, id)
        };
        let code = |lang: &str, c: &str| super::highlight::highlight(lang, c);
        let r = markdown::render(text, &markdown::Context { link: &link, code: &code, shift, id_prefix: prefix });
        let where_ = item_where(k, item);
        out.errors.extend(r.errors.into_iter().map(|e| format!("{where_}: {e}")));
        out.headings.extend(r.headings.into_iter().filter(|h| h.level <= 3));
        out.text.push_str(&r.text);
        r.html
    }

    fn text_for<'a>(&self, k: &Krate, item: &'a Value, texts: &'a Texts) -> (&'a str, bool) {
        let key = self.by_id.get(&(k.name.clone(), id_key(&item["id"]))).map(|p| p.key.clone()).unwrap_or_default();
        match texts.get(&key) {
            Some(t) => (t.as_str(), true),
            None => (docs(item), false),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn module_page(&self, k: &Krate, m: &Value, path: &[String], members: &[(&Value, &str)], submodules: &[(&Value, &str)], reexports: &[&Value], texts: &Texts) -> Page {
        let title = if path.len() == 1 { format!("Crate {}", path[0]) } else { format!("Module {}", path.join("::")) };
        let mut page = Page {
            url: format!("api/{}/index.html", path.join("/")),
            title: path.join("::"),
            kind: "module",
            body: String::new(),
            headings: Vec::new(),
            text: String::new(),
            summary: summary(docs(m)),
            errors: Vec::new(),
            records: Vec::new(),
        };
        let mut body = format!("<h1 class=\"item-title\"><span class=\"kind\">{}</span> {}</h1>\n", if path.len() == 1 { "Crate" } else { "Module" }, crumbs(path));
        let _ = title;
        let (text, _) = self.text_for(k, m, texts);
        body.push_str(&format!("<div class=\"docblock\">{}</div>\n", self.render_docs(k, m, text, 1, "", &mut page)));
        body.push_str(&figures(&page.title));
        // The children, by kind.
        let mut groups: BTreeMap<usize, (&str, Vec<(&Value, &str)>)> = BTreeMap::new();
        let order = [("use", "Re-exports"), ("module", "Modules"), ("macro", "Macros"), ("struct", "Structs"), ("enum", "Enums"), ("trait", "Traits"), ("function", "Functions"), ("constant", "Constants"), ("static", "Statics"), ("type_alias", "Type aliases")];
        let all = reexports.iter().map(|u| (*u, use_name(u))).chain(submodules.iter().copied()).chain(members.iter().copied());
        for (c, n) in all {
            if let Some(pos) = order.iter().position(|(kk, _)| *kk == kind(c)) {
                groups.entry(pos).or_insert((order[pos].1, Vec::new())).1.push((c, n));
            }
        }
        for (pos, (heading, mut items)) in groups {
            items.sort_by(|a, b| a.1.cmp(b.1));
            let gid = heading.to_lowercase().replace(' ', "-");
            body.push_str(&format!("<h2 id=\"{gid}\" class=\"section\"><a class=\"anchor\" href=\"#{gid}\" aria-hidden=\"true\">#</a>{heading}</h2>\n"));
            page.headings.push(Heading { level: 2, id: gid.clone(), text: heading.to_string() });
            let kk = order[pos].0;
            match kk {
                "use" => {
                    body.push_str("<dl class=\"item-list\">\n");
                    for (c, _) in items {
                        let u = &c["inner"]["use"];
                        let target = u["id"].clone();
                        let href = if target.is_null() { None } else { self.url_of(k, &target) };
                        let src = u["source"].as_str().unwrap_or("");
                        let shown = format!("<code>pub use {}{}</code>", escape(src), if u["name"].as_str() != src.rsplit("::").next() { format!(" as {}", escape(u["name"].as_str().unwrap_or(""))) } else { String::new() });
                        let summ = target_summary(self, k, &target);
                        match href {
                            Some(h) => body.push_str(&format!("<dt><a href=\"{h}\">{shown}</a></dt><dd>{summ}</dd>\n")),
                            None => body.push_str(&format!("<dt>{shown}</dt><dd>{summ}</dd>\n")),
                        }
                    }
                    body.push_str("</dl>\n");
                }
                "module" | "struct" | "enum" | "trait" => {
                    body.push_str("<dl class=\"item-list\">\n");
                    for (c, n) in items {
                        let href = self.by_id.get(&(k.name.clone(), id_key(&c["id"]))).map(|p| p.url.clone()).unwrap_or_default();
                        let (text, _) = self.text_for(k, c, texts);
                        let s = self.render_docs(k, c, &summary(text), 0, "", &mut Page::scratch());
                        body.push_str(&format!("<dt><a class=\"{kk}\" href=\"{href}\">{}</a></dt><dd>{}</dd>\n", escape(n), strip_p(&s)));
                    }
                    body.push_str("</dl>\n");
                }
                _ => {
                    for (c, n) in items {
                        body.push_str(&self.entry(k, c, n, kk, texts, &mut page));
                    }
                }
            }
        }
        page.body = body;
        page
    }

    /// A function, constant, macro or type alias with its declaration and docs, on its module's page.
    fn entry(&self, k: &Krate, c: &Value, n: &str, kk: &str, texts: &Texts, page: &mut Page) -> String {
        let short = short_kind(kk);
        let id = format!("{short}.{n}");
        page.headings.push(Heading { level: 3, id: id.clone(), text: n.to_string() });
        page.text.push_str(n);
        page.text.push('\n');
        let decl = match kk {
            "function" => self.fn_sig(k, c),
            "constant" => {
                let inner = &c["inner"]["constant"];
                format!("<span class=\"k\">pub const</span> <span class=\"cn\">{}</span>: {}", escape(n), self.ty(k, &inner["type"]))
            }
            "static" => {
                let inner = &c["inner"]["static"];
                format!("<span class=\"k\">pub static</span> {}: {}", escape(n), self.ty(k, &inner["type"]))
            }
            "macro" => {
                let src = c["inner"]["macro"].as_str().unwrap_or("");
                escape(src)
            }
            "type_alias" => {
                let inner = &c["inner"]["type_alias"];
                format!("<span class=\"k\">pub type</span> <span class=\"t\">{}</span>{} = {};", escape(n), self.generics(k, &inner["generics"]), self.ty(k, &inner["type"]))
            }
            _ => escape(n),
        };
        let (text, _) = self.text_for(k, c, texts);
        page.records.push((n.to_string(), id.clone(), kind_word(kk).to_string(), summary(text)));
        let docs = self.render_docs(k, c, text, 3, &format!("{id}-"), page);
        let src = source_link(c);
        format!(
            "<section class=\"entry\" id=\"{id}\">\n<h3 class=\"entry-title\"><a class=\"anchor\" href=\"#{id}\" aria-hidden=\"true\">#</a><span class=\"kind\">{}</span> <code>{}</code>{src}</h3>\n<pre class=\"code decl\"><code>{decl}</code></pre>\n<div class=\"docblock\">{docs}</div>\n</section>\n",
            kind_word(kk),
            escape(n)
        )
    }

    fn type_page(&self, k: &Krate, t: &Value, n: &str, path: &[String], texts: &Texts) -> Page {
        let kk = kind(t);
        let mut full = path.to_vec();
        full.push(n.to_string());
        let mut page = Page {
            url: format!("api/{}/{kk}.{n}.html", path.join("/")),
            title: full.join("::"),
            kind: match kk {
                "struct" => "struct",
                "enum" => "enum",
                "trait" => "trait",
                _ => "union",
            },
            body: String::new(),
            headings: Vec::new(),
            text: String::new(),
            summary: summary(docs(t)),
            errors: Vec::new(),
            records: Vec::new(),
        };
        let inner = &t["inner"][kk];
        let mut body = format!("<h1 class=\"item-title\"><span class=\"kind\">{}</span> {}::<span class=\"t\">{}</span>{}</h1>\n", kind_word(kk), crumbs(path), escape(n), source_link(t));
        body.push_str(&format!("<pre class=\"code decl\"><code>{}</code></pre>\n", self.type_decl(k, t)));
        body.push_str(&flags_diagram(t, n));
        let (text, _) = self.text_for(k, t, texts);
        body.push_str(&format!("<div class=\"docblock\">{}</div>\n", self.render_docs(k, t, text, 1, "", &mut page)));
        body.push_str(&figures(&page.title));
        // Fields.
        let fields: Vec<Value> = ids(&inner["kind"]["plain"]["fields"]);
        let fields: Vec<&Value> = fields.iter().filter_map(|f| k.item(f)).filter(|f| !hidden(f)).collect();
        if !fields.is_empty() {
            body.push_str(&self.section("fields", "Fields", &mut page));
            for f in fields {
                let fid = format!("field.{}", name(f));
                let (text, _) = self.text_for(k, f, texts);
                page.records.push((name(f).to_string(), fid.clone(), "field".into(), summary(text)));
                page.headings.push(Heading { level: 3, id: fid.clone(), text: name(f).to_string() });
                let docs = self.render_docs(k, f, text, 3, &format!("{fid}-"), &mut page);
                body.push_str(&format!(
                    "<section class=\"entry\" id=\"{fid}\"><h3 class=\"entry-title\"><a class=\"anchor\" href=\"#{fid}\" aria-hidden=\"true\">#</a><code>{}: {}</code></h3><div class=\"docblock\">{docs}</div></section>\n",
                    escape(name(f)),
                    self.ty(k, &f["inner"]["struct_field"])
                ));
            }
        }
        // Variants.
        let variants: Vec<Value> = ids(&inner["variants"]);
        if !variants.is_empty() {
            body.push_str(&self.section("variants", "Variants", &mut page));
            for v in variants.iter().filter_map(|v| k.item(v)).filter(|v| !hidden(v)) {
                let vid = format!("variant.{}", name(v));
                let vi = &v["inner"]["variant"];
                let mut decl = format!("<span class=\"t\">{}</span>", escape(name(v)));
                if let Some(tuple) = vi["kind"]["tuple"].as_array() {
                    let parts: Vec<String> = tuple.iter().filter_map(|f| k.item(f)).map(|f| self.ty(k, &f["inner"]["struct_field"])).collect();
                    decl.push_str(&format!("({})", parts.join(", ")));
                }
                if let Some(d) = vi["discriminant"]["expr"].as_str() {
                    decl.push_str(&format!(" = <span class=\"n\">{}</span>", escape(d)));
                }
                let (text, _) = self.text_for(k, v, texts);
                page.records.push((name(v).to_string(), vid.clone(), "variant".into(), summary(text)));
                let docs = self.render_docs(k, v, text, 3, &format!("{vid}-"), &mut page);
                page.headings.push(Heading { level: 3, id: vid.clone(), text: name(v).to_string() });
                body.push_str(&format!("<section class=\"entry\" id=\"{vid}\"><h3 class=\"entry-title\"><a class=\"anchor\" href=\"#{vid}\" aria-hidden=\"true\">#</a><code>{decl}</code></h3><div class=\"docblock\">{docs}</div></section>\n"));
            }
        }
        // A trait's own items.
        if kk == "trait" {
            let items: Vec<Value> = ids(&inner["items"]);
            if !items.is_empty() {
                body.push_str(&self.section("required-methods", "Methods", &mut page));
                for x in items.iter().filter_map(|x| k.item(x)).filter(|x| !hidden(x)) {
                    body.push_str(&self.member(k, x, texts, &mut page));
                }
            }
            let impls: Vec<String> = ids(&inner["implementations"])
                .iter()
                .filter_map(|i| k.item(i))
                .map(|i| self.ty(k, &i["inner"]["impl"]["for"]))
                .collect();
            if !impls.is_empty() {
                body.push_str(&self.section("implementors", "Implemented by", &mut page));
                body.push_str(&format!("<ul class=\"impls\">{}</ul>\n", impls.iter().map(|x| format!("<li><code>{x}</code></li>")).collect::<String>()));
            }
        }
        // Inherent impls: their items; trait impls: a list.
        let mut own = String::new();
        let own_at = page.headings.len();
        let mut traits = Vec::new();
        let mut flags_methods = Vec::new();
        for im in ids(&inner["impls"]) {
            let Some(i) = k.item(&im) else { continue };
            let imp = &i["inner"]["impl"];
            if imp["is_synthetic"].as_bool() == Some(true) || !imp["blanket_impl"].is_null() {
                continue;
            }
            if !imp["trait"].is_null() {
                traits.push(format!("{}{}", if imp["is_negative"].as_bool() == Some(true) { "!" } else { "" }, self.path_html(k, &imp["trait"])));
                continue;
            }
            let bitflags = self.bitflags_impls.contains(&(k.name.clone(), id_key(&im)));
            for x in ids(&imp["items"]).iter().filter_map(|x| k.item(x)).filter(|x| !hidden(x)) {
                if bitflags && kind(x) == "function" {
                    flags_methods.push(name(x).to_string());
                    continue;
                }
                own.push_str(&self.member(k, x, texts, &mut page));
            }
        }
        if !own.is_empty() {
            // Its heading before those of its entries.
            body.push_str(&self.section("implementations", "Methods and constants", &mut page));
            let h = page.headings.pop().expect("the section's heading");
            page.headings.insert(own_at, h);
            body.push_str(&own);
        }
        if !flags_methods.is_empty() {
            flags_methods.sort();
            body.push_str(&self.section("flag-methods", "Methods of every set of flags", &mut page));
            body.push_str(&format!(
                "<p class=\"note\">Made by the crate <code>bitflags</code>, the same for every set of flags: {}.</p>\n",
                flags_methods.iter().map(|m| format!("<code>{}</code>", escape(m))).collect::<Vec<_>>().join(", ")
            ));
        }
        if !traits.is_empty() {
            traits.sort();
            traits.dedup();
            body.push_str(&self.section("trait-implementations", "Traits it implements", &mut page));
            body.push_str(&format!("<ul class=\"impls\">{}</ul>\n", traits.iter().map(|x| format!("<li><code>{x}</code></li>")).collect::<String>()));
        }
        page.body = body;
        page
    }

    fn section(&self, id: &str, title: &str, page: &mut Page) -> String {
        page.headings.push(Heading { level: 2, id: id.to_string(), text: title.to_string() });
        format!("<h2 id=\"{id}\" class=\"section\"><a class=\"anchor\" href=\"#{id}\" aria-hidden=\"true\">#</a>{title}</h2>\n")
    }

    /// A method, associated constant or associated type.
    fn member(&self, k: &Krate, x: &Value, texts: &Texts, page: &mut Page) -> String {
        let n = name(x);
        let (anchor, decl) = match kind(x) {
            "function" => ("method", self.fn_sig(k, x)),
            "assoc_const" => {
                let a = &x["inner"]["assoc_const"];
                let value = a["value"].as_str().map(|v| format!(" = <span class=\"n\">{}</span>", escape(v))).unwrap_or_default();
                ("const", format!("<span class=\"k\">pub const</span> <span class=\"cn\">{}</span>: {}{value}", escape(n), self.ty(k, &a["type"])))
            }
            "assoc_type" => {
                let a = &x["inner"]["assoc_type"];
                let ty = if a["type"].is_null() { String::new() } else { format!(" = {}", self.ty(k, &a["type"])) };
                ("type", format!("<span class=\"k\">type</span> <span class=\"t\">{}</span>{ty}", escape(n)))
            }
            _ => ("method", escape(n)),
        };
        let id = format!("{anchor}.{n}");
        page.headings.push(Heading { level: 3, id: id.clone(), text: n.to_string() });
        let (text, _) = self.text_for(k, x, texts);
        page.records.push((n.to_string(), id.clone(), anchor.to_string(), summary(text)));
        let docs = self.render_docs(k, x, text, 3, &format!("{id}-"), page);
        format!(
            "<section class=\"entry\" id=\"{id}\">\n<h3 class=\"entry-title\"><a class=\"anchor\" href=\"#{id}\" aria-hidden=\"true\">#</a><code>{}</code>{}</h3>\n<pre class=\"code decl\"><code>{decl}</code></pre>\n<div class=\"docblock\">{docs}</div>\n</section>\n",
            escape(n),
            source_link(x)
        )
    }

    fn type_decl(&self, k: &Krate, t: &Value) -> String {
        let kk = kind(t);
        let n = escape(name(t));
        let inner = &t["inner"][kk];
        let g = self.generics(k, &inner["generics"]);
        match kk {
            "struct" => {
                let kind = &inner["kind"];
                if kind.as_str() == Some("unit") {
                    format!("<span class=\"k\">pub struct</span> <span class=\"t\">{n}</span>{g};")
                } else if let Some(tuple) = kind["tuple"].as_array() {
                    let parts: Vec<String> = tuple
                        .iter()
                        .map(|f| match k.item(f) {
                            Some(f) => format!("<span class=\"k\">pub</span> {}", self.ty(k, &f["inner"]["struct_field"])),
                            None => "<span class=\"c\">/* private */</span>".into(),
                        })
                        .collect();
                    format!("<span class=\"k\">pub struct</span> <span class=\"t\">{n}</span>{g}({});", parts.join(", "))
                } else {
                    let fields: Vec<String> = ids(&kind["plain"]["fields"])
                        .iter()
                        .filter_map(|f| k.item(f))
                        .map(|f| format!("    <span class=\"k\">pub</span> {}: {},", escape(name(f)), self.ty(k, &f["inner"]["struct_field"])))
                        .collect();
                    let hidden = if kind["plain"]["has_stripped_fields"].as_bool() == Some(true) { "    <span class=\"c\">/* private fields */</span>\n" } else { "" };
                    if fields.is_empty() && !hidden.is_empty() {
                        format!("<span class=\"k\">pub struct</span> <span class=\"t\">{n}</span>{g} {{ <span class=\"c\">/* private fields */</span> }}")
                    } else {
                        format!("<span class=\"k\">pub struct</span> <span class=\"t\">{n}</span>{g} {{\n{}\n{hidden}}}", fields.join("\n"))
                    }
                }
            }
            "enum" => {
                let vs: Vec<String> = ids(&inner["variants"]).iter().filter_map(|v| k.item(v)).map(|v| format!("    <span class=\"t\">{}</span>,", escape(name(v)))).collect();
                format!("<span class=\"k\">pub enum</span> <span class=\"t\">{n}</span>{g} {{\n{}\n}}", vs.join("\n"))
            }
            "trait" => {
                let bounds = self.bounds(k, &inner["bounds"]);
                let b = if bounds.is_empty() { String::new() } else { format!(": {bounds}") };
                format!("<span class=\"k\">pub trait</span> <span class=\"t\">{n}</span>{g}{b} {{ … }}")
            }
            _ => n,
        }
    }

    fn fn_sig(&self, k: &Krate, f: &Value) -> String {
        let inner = &f["inner"]["function"];
        let h = &inner["header"];
        let mut s = String::from("<span class=\"k\">pub ");
        if h["is_const"].as_bool() == Some(true) {
            s.push_str("const ");
        }
        if h["is_unsafe"].as_bool() == Some(true) {
            s.push_str("unsafe ");
        }
        if let Some(abi) = h["abi"].as_object().and_then(|o| o.keys().next()) {
            s.push_str(&format!("extern \"{abi}\" "));
        }
        s.push_str("fn</span> ");
        s.push_str(&format!("<span class=\"f\">{}</span>", escape(name(f))));
        s.push_str(&self.generics(k, &inner["generics"]));
        let params: Vec<String> = inner["sig"]["inputs"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| {
                let pn = p[0].as_str().unwrap_or("_");
                let ty = &p[1];
                if pn == "self" {
                    return match ty.get("borrowed_ref") {
                        Some(r) => format!("&amp;{}<span class=\"k\">self</span>", if r["is_mutable"].as_bool() == Some(true) { "<span class=\"k\">mut</span> " } else { "" }),
                        None => "<span class=\"k\">self</span>".to_string(),
                    };
                }
                format!("{}: {}", escape(pn), self.ty(k, ty))
            })
            .collect();
        let one_line = params.iter().map(|p| markdown::strip_tags(p).len() + 2).sum::<usize>() + name(f).len() < 80;
        if one_line {
            s.push_str(&format!("({})", params.join(", ")));
        } else {
            s.push_str(&format!("(\n    {},\n)", params.join(",\n    ")));
        }
        let out = &inner["sig"]["output"];
        if !out.is_null() {
            s.push_str(&format!(" -&gt; {}", self.ty(k, out)));
        }
        s.push_str(&self.where_clause(k, &inner["generics"]));
        s
    }

    fn generics(&self, k: &Krate, g: &Value) -> String {
        let params: Vec<String> = g["params"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| {
                let n = escape(p["name"].as_str().unwrap_or(""));
                let kind = &p["kind"];
                if let Some(t) = kind.get("type") {
                    if t["is_synthetic"].as_bool() == Some(true) {
                        return None;
                    }
                    let b = self.bounds(k, &t["bounds"]);
                    return Some(if b.is_empty() { format!("<span class=\"t\">{n}</span>") } else { format!("<span class=\"t\">{n}</span>: {b}") });
                }
                if let Some(c) = kind.get("const") {
                    return Some(format!("<span class=\"k\">const</span> {n}: {}", self.ty(k, &c["type"])));
                }
                if kind.get("lifetime").is_some() {
                    return Some(format!("<span class=\"l\">{n}</span>"));
                }
                None
            })
            .collect();
        if params.is_empty() {
            String::new()
        } else {
            format!("&lt;{}&gt;", params.join(", "))
        }
    }

    fn where_clause(&self, k: &Krate, g: &Value) -> String {
        let preds: Vec<String> = g["where_predicates"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| {
                let b = p.get("bound_predicate")?;
                Some(format!("{}: {}", self.ty(k, &b["type"]), self.bounds(k, &b["bounds"])))
            })
            .collect();
        if preds.is_empty() {
            String::new()
        } else {
            format!("\n<span class=\"k\">where</span>\n    {}", preds.join(",\n    "))
        }
    }

    fn bounds(&self, k: &Krate, b: &Value) -> String {
        b.as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| {
                if let Some(t) = x.get("trait_bound") {
                    let m = if t["modifier"].as_str() == Some("maybe") { "?" } else { "" };
                    return Some(format!("{m}{}", self.path_html(k, &t["trait"])));
                }
                x.get("outlives").and_then(Value::as_str).map(|l| format!("<span class=\"l\">{}</span>", escape(l)))
            })
            .collect::<Vec<_>>()
            .join(" + ")
    }

    /// A path with its generic arguments, linked.
    fn path_html(&self, k: &Krate, p: &Value) -> String {
        let path = p["path"].as_str().unwrap_or("");
        let short = path.rsplit("::").next().unwrap_or(path).trim_start_matches("$crate::");
        let n = format!("<span class=\"t\">{}</span>", escape(short));
        let linked = match self.url_of(k, &p["id"]) {
            Some(u) => format!("<a href=\"{u}\">{n}</a>"),
            None => n,
        };
        format!("{linked}{}", self.generic_args(k, &p["args"]))
    }

    fn generic_args(&self, k: &Krate, a: &Value) -> String {
        if a.is_null() {
            return String::new();
        }
        if let Some(ab) = a.get("angle_bracketed") {
            let mut parts: Vec<String> = ab["args"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|x| {
                    if let Some(t) = x.get("type") {
                        self.ty(k, t)
                    } else if let Some(l) = x.get("lifetime").and_then(Value::as_str) {
                        format!("<span class=\"l\">{}</span>", escape(l))
                    } else if let Some(c) = x.get("const") {
                        escape(c["expr"].as_str().unwrap_or("_"))
                    } else {
                        "_".into()
                    }
                })
                .collect();
            for c in ab["constraints"].as_array().into_iter().flatten() {
                if let Some(t) = c["binding"]["equality"].get("type") {
                    parts.push(format!("{} = {}", escape(c["name"].as_str().unwrap_or("")), self.ty(k, t)));
                }
            }
            if parts.is_empty() {
                return String::new();
            }
            return format!("&lt;{}&gt;", parts.join(", "));
        }
        if let Some(pz) = a.get("parenthesized") {
            let ins: Vec<String> = pz["inputs"].as_array().into_iter().flatten().map(|t| self.ty(k, t)).collect();
            let out = if pz["output"].is_null() { String::new() } else { format!(" -&gt; {}", self.ty(k, &pz["output"])) };
            return format!("({}){out}", ins.join(", "));
        }
        String::new()
    }

    /// A type, linked.
    fn ty(&self, k: &Krate, t: &Value) -> String {
        if let Some(p) = t.get("resolved_path") {
            return self.path_html(k, p);
        }
        if let Some(p) = t.get("primitive").and_then(Value::as_str) {
            return format!("<span class=\"t\">{}</span>", escape(p));
        }
        if let Some(g) = t.get("generic").and_then(Value::as_str) {
            return format!("<span class=\"t\">{}</span>", escape(g));
        }
        if let Some(r) = t.get("borrowed_ref") {
            let l = r["lifetime"].as_str().map(|l| format!("<span class=\"l\">{}</span> ", escape(l))).unwrap_or_default();
            let m = if r["is_mutable"].as_bool() == Some(true) { "<span class=\"k\">mut</span> " } else { "" };
            return format!("&amp;{l}{m}{}", self.ty(k, &r["type"]));
        }
        if let Some(r) = t.get("raw_pointer") {
            let m = if r["is_mutable"].as_bool() == Some(true) { "mut" } else { "const" };
            return format!("*<span class=\"k\">{m}</span> {}", self.ty(k, &r["type"]));
        }
        if let Some(s) = t.get("slice") {
            return format!("[{}]", self.ty(k, s));
        }
        if let Some(a) = t.get("array") {
            return format!("[{}; {}]", self.ty(k, &a["type"]), escape(a["len"].as_str().unwrap_or("_")));
        }
        if let Some(tu) = t.get("tuple").and_then(Value::as_array) {
            let parts: Vec<String> = tu.iter().map(|x| self.ty(k, x)).collect();
            return format!("({})", parts.join(", "));
        }
        if let Some(b) = t.get("impl_trait") {
            return format!("<span class=\"k\">impl</span> {}", self.bounds(k, b));
        }
        if let Some(d) = t.get("dyn_trait") {
            let traits: Vec<String> = d["traits"].as_array().into_iter().flatten().map(|x| self.path_html(k, &x["trait"])).collect();
            return format!("<span class=\"k\">dyn</span> {}", traits.join(" + "));
        }
        if let Some(q) = t.get("qualified_path") {
            let self_ty = self.ty(k, &q["self_type"]);
            let n = escape(q["name"].as_str().unwrap_or(""));
            if q["trait"].is_null() {
                return format!("{self_ty}::{n}");
            }
            return format!("&lt;{self_ty} <span class=\"k\">as</span> {}&gt;::{n}", self.path_html(k, &q["trait"]));
        }
        if let Some(f) = t.get("function_pointer") {
            let ins: Vec<String> = f["sig"]["inputs"].as_array().into_iter().flatten().map(|p| self.ty(k, &p[1])).collect();
            let out = if f["sig"]["output"].is_null() { String::new() } else { format!(" -&gt; {}", self.ty(k, &f["sig"]["output"])) };
            let unsafe_ = if f["header"]["is_unsafe"].as_bool() == Some(true) { "<span class=\"k\">unsafe</span> " } else { "" };
            let abi = f["header"]["abi"].as_object().and_then(|o| o.keys().next()).map(|a| format!("<span class=\"k\">extern</span> \"{a}\" ")).unwrap_or_default();
            return format!("{unsafe_}{abi}<span class=\"k\">fn</span>({}){out}", ins.join(", "));
        }
        if t.get("infer").is_some() {
            return "_".into();
        }
        "?".into()
    }

    /// Every entry with its key and its English docs, for the German texts' check.
    pub fn entries(&self) -> Vec<(String, String)> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for k in &self.crates {
            for (id, i) in k.index() {
                if i["crate_id"].as_u64() != Some(0) {
                    continue;
                }
                if let Some(p) = self.by_id.get(&(k.name.clone(), id.clone())) {
                    if seen.insert(p.key.clone()) {
                        out.push((p.key.clone(), docs(i).to_string()));
                    }
                }
            }
        }
        out.sort();
        out
    }
}

impl Page {
    /// A page whose output is thrown away (summaries in lists).
    fn scratch() -> Page {
        Page { url: String::new(), title: String::new(), kind: "module", body: String::new(), headings: Vec::new(), text: String::new(), summary: String::new(), errors: Vec::new(), records: Vec::new() }
    }
}

fn use_name(i: &Value) -> &str {
    if kind(i) == "use" {
        i["inner"]["use"]["name"].as_str().unwrap_or("")
    } else {
        name(i)
    }
}

/// The first paragraph's first sentence.
pub fn summary(docs: &str) -> String {
    let para: String = docs.split("\n\n").next().unwrap_or("").replace('\n', " ");
    if para.trim_start().starts_with('#') || para.trim_start().starts_with("```") {
        return String::new();
    }
    // Up to the first ". " that isn't inside a code span.
    let mut code = false;
    let chars: Vec<char> = para.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        if *c == '`' {
            code = !code;
        }
        if *c == '.' && !code && chars.get(i + 1).is_none_or(|n| *n == ' ') {
            return chars[..=i].iter().collect();
        }
    }
    para
}

fn target_summary(api: &Api, k: &Krate, target: &Value) -> String {
    // The summary of a re-exported item: from the crate it comes from.
    let p = &k.json["paths"][id_key(target)];
    let path: Vec<String> = p["path"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect();
    let Some(first) = path.first() else { return String::new() };
    let Some(other) = api.crates.iter().find(|c| &c.name == first) else { return String::new() };
    let joined = path.join("::");
    for i in other.index().values() {
        if i["crate_id"].as_u64() == Some(0) {
            if let Some(pl) = api.by_id.get(&(other.name.clone(), id_key(&i["id"]))) {
                if pl.key == joined {
                    let link = |_: &str| -> Option<String> { Some("#".into()) };
                    let code = |l: &str, c: &str| super::highlight::highlight(l, c);
                    let r = markdown::render(&summary(docs(i)), &markdown::Context { link: &link, code: &code, shift: 0, id_prefix: "" });
                    return strip_p(&markdown::strip_tags(&r.html).replace('&', "&amp;").replace('<', "&lt;"));
                }
            }
        }
    }
    String::new()
}

fn strip_p(s: &str) -> String {
    s.trim().trim_start_matches("<p>").trim_end_matches("</p>").to_string()
}

fn short_kind(k: &str) -> &'static str {
    match k {
        "function" => "fn",
        "constant" => "const",
        "static" => "static",
        "macro" | "proc_macro" => "macro",
        "type_alias" => "type",
        "module" => "mod",
        _ => "item",
    }
}

fn kind_word(k: &str) -> &'static str {
    match k {
        "function" => "fn",
        "constant" => "const",
        "static" => "static",
        "macro" => "macro",
        "type_alias" => "type",
        "struct" => "Struct",
        "enum" => "Enum",
        "trait" => "Trait",
        "union" => "Union",
        _ => "",
    }
}

fn crumbs(path: &[String]) -> String {
    let mut s = String::new();
    for (i, p) in path.iter().enumerate() {
        if i > 0 {
            s.push_str("::");
        }
        let up = format!("@/api/{}/index.html", path[..=i].join("/"));
        s.push_str(&format!("<a href=\"{up}\">{}</a>", escape(p)));
    }
    s
}

fn span(i: &Value) -> (&str, usize) {
    (i["span"]["filename"].as_str().unwrap_or(""), i["span"]["begin"][0].as_u64().unwrap_or(1) as usize)
}

/// "file:line" of an entry, shown small next to its title.
fn source_link(i: &Value) -> String {
    let (f, l) = span(i);
    if f.is_empty() {
        return String::new();
    }
    format!("<span class=\"src\" title=\"Where it is written\">{}:{l}</span>", escape(f))
}

fn item_where(k: &Krate, i: &Value) -> String {
    let (f, l) = span(i);
    format!("{} {} ({f}:{l})", k.name, name(i))
}

/// The diagrams of a page (`diagrams::ON_API_PAGES`); the frame draws them in the page's language.
fn figures(path: &str) -> String {
    let Some((_, names)) = super::diagrams::ON_API_PAGES.iter().find(|(p, _)| *p == path) else {
        return String::new();
    };
    let inner: String = names.iter().map(|n| format!("<!--diagram-figure:{n}-->")).collect();
    format!("<div class=\"figures\">{inner}</div>\n")
}

/// For a set of flags (`bitflags!`): which bits its flags are.
fn flags_diagram(t: &Value, n: &str) -> String {
    let (f, l) = span(t);
    let root = crate::util::root();
    let Some(text) = [root.join("c64-rs"), root.clone()].iter().find_map(|d| std::fs::read_to_string(d.join(f)).ok()) else {
        return String::new();
    };
    // Only what bitflags! makes: the line of the type, or the lines just before it, say so.
    let before: Vec<&str> = text.lines().take(l).collect();
    if !before.iter().rev().take(40).any(|x| x.trim_start().starts_with("bitflags!")) {
        return String::new();
    }
    match super::diagrams::flags_from_source(&text, l, n) {
        Some((w, flags)) if !flags.is_empty() => format!("<div class=\"dg-bits\">{}</div>\n", super::diagrams::flags_svg(w, &flags)),
        _ => String::new(),
    }
}

/// A line of a file of the workspace or of the repository.
fn source_lines(f: &str, n: usize) -> Option<String> {
    let root = crate::util::root();
    let text = [root.join("c64-rs"), root.clone()].iter().find_map(|d| std::fs::read_to_string(d.join(f)).ok())?;
    text.lines().nth(n - 1).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summaries() {
        assert_eq!(summary("Moves a sprite: `x.y` is it. More."), "Moves a sprite: `x.y` is it.");
        assert_eq!(summary("One line\nwrapped. Two."), "One line wrapped.");
        assert_eq!(summary("# Heading\n\ntext"), "");
        assert_eq!(summary("No full stop"), "No full stop");
    }

    #[test]
    fn core_links() {
        let p: Vec<String> = ["core", "fmt", "Display"].iter().map(|s| s.to_string()).collect();
        assert_eq!(core_url(&p, "trait").as_deref(), Some("https://doc.rust-lang.org/core/fmt/trait.Display.html"));
    }
}

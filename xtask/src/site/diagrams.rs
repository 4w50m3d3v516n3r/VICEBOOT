//! The site's diagrams (ADR 0080, D2): SVG, drawn by code, in English and German, put into the page
//! itself so that the site's colours (light or dark) apply to them.
//!
//! - Named diagrams of the machine, for `![caption](diagram:<name>)` in any Markdown: the palette,
//!   the memory map, the screen, a picture's lines, a raster line's cycles, the VIC's banks, a
//!   character, a sprite, the SID's envelope.
//! - The bits of every set of flags (`bitflags!`), read from the source, on the flags' page.
//!
//! Numbers come from the SDK and from `docs/c64-notes.md` (where they were measured). The colours are
//! VICE's palette, as in the site's CSS.

use super::layout::Lang;
use super::markdown::escape;

/// The 16 colours: VICE's RGB, the SDK's name, the English and German words.
pub const PALETTE: [(&str, &str, &str, &str); 16] = [
    ("#000000", "Black", "black", "schwarz"),
    ("#ffffff", "White", "white", "weiß"),
    ("#68372b", "Red", "red", "rot"),
    ("#70a4b2", "Cyan", "cyan", "türkis"),
    ("#6f3d86", "Purple", "purple", "violett"),
    ("#588d43", "Green", "green", "grün"),
    ("#352879", "Blue", "blue", "blau"),
    ("#b8c76f", "Yellow", "yellow", "gelb"),
    ("#6f4f25", "Orange", "orange", "orange"),
    ("#433900", "Brown", "brown", "braun"),
    ("#9a6759", "LightRed", "light red", "hellrot"),
    ("#444444", "DarkGray", "dark grey", "dunkelgrau"),
    ("#6c6c6c", "Gray", "grey", "grau"),
    ("#9ad284", "LightGreen", "light green", "hellgrün"),
    ("#6c5eb5", "LightBlue", "light blue", "hellblau"),
    ("#959595", "LightGray", "light grey", "hellgrau"),
];

/// The names of the diagrams `diagram:<name>` can show.
pub const NAMES: &[&str] = &["palette", "memory-map", "screen", "frame", "raster-line", "vic-banks", "character", "sprite", "sid-envelope"];

/// The API pages that show a diagram below their text, by the page's path.
pub const ON_API_PAGES: &[(&str, &[&str])] = &[
    ("c64_mem", &["memory-map"]),
    ("c64_sys::map", &["memory-map"]),
    ("c64_sys::vic", &["screen", "frame", "raster-line"]),
    ("c64_sys::vic::Color", &["palette"]),
    ("c64_sys::vic::Bank", &["vic-banks"]),
    ("c64_sys::vic::Sprite", &["sprite"]),
    ("c64_sys::sid", &["sid-envelope"]),
    ("c64_sound", &["sid-envelope"]),
    ("c64_irq", &["frame", "raster-line"]),
    ("c64_gfx::Shapes", &["sprite"]),
    ("c64_gfx::Characters", &["character"]),
    ("c64lib_common::shape", &["sprite", "character"]),
];

/// The caption of a named diagram.
pub fn caption(name: &str, lang: Lang) -> &'static str {
    let (en, de) = match name {
        "palette" => ("The 16 colours, with their numbers and their names in the SDK.", "Die 16 Farben, mit ihren Nummern und ihren Namen im SDK."),
        "memory-map" => ("The 64 KB as a program finds them: RAM, and on top of it the chips and the KERNAL.", "Die 64 KB, wie ein Programm sie vorfindet: RAM, und darüber die Chips und der KERNAL."),
        "screen" => ("The screen: where a character's byte is, where sprites are, which raster lines it covers.", "Der Bildschirm: wo das Byte eines Zeichens liegt, wo Sprites sind, welche Rasterzeilen er belegt."),
        "frame" => ("One picture, line by line, to scale.", "Ein Bild, Zeile für Zeile, maßstabsgetreu."),
        "raster-line" => ("One raster line: whose turn each of the 63 cycles is.", "Eine Rasterzeile: wem jeder der 63 Takte gehört."),
        "vic-banks" => ("The four banks the VIC can look at.", "Die vier Bänke, die der VIC ansehen kann."),
        "character" => ("A character: 8 bytes, one for each row of dots.", "Ein Zeichen: 8 Bytes, eines für jede Punktzeile."),
        "sprite" => ("A sprite: 63 bytes, 3 for each of its 21 rows.", "Ein Sprite: 63 Bytes, 3 für jede seiner 21 Zeilen."),
        "sid-envelope" => ("A note's volume over time, and how long each step takes.", "Die Lautstärke eines Tons über die Zeit, und wie lange jeder Abschnitt dauert."),
        _ => ("", ""),
    };
    if lang == Lang::En { en } else { de }
}

/// A named diagram in `lang`, or `None` for a name that doesn't exist.
pub fn named(name: &str, lang: Lang) -> Option<String> {
    let t = |en: &'static str, de: &'static str| if lang == Lang::En { en } else { de };
    Some(match name {
        "palette" => palette(lang),
        "memory-map" => memory_map(&t),
        "screen" => screen(&t),
        "frame" => frame(&t),
        "raster-line" => raster_line(&t),
        "vic-banks" => vic_banks(&t),
        "character" => character(&t),
        "sprite" => sprite(&t),
        "sid-envelope" => sid_envelope(&t),
        _ => return None,
    })
}

type T<'a> = &'a dyn Fn(&'static str, &'static str) -> &'static str;

/// An SVG of `w` × `h` user units; it scales with the page.
fn svg(w: u32, h: u32, label: &str, body: &str) -> String {
    format!("<svg class=\"dg\" viewBox=\"0 0 {w} {h}\" role=\"img\" aria-label=\"{}\" xmlns=\"http://www.w3.org/2000/svg\">{body}</svg>", escape(label))
}

fn text(x: f32, y: f32, s: &str, class: &str, anchor: &str) -> String {
    format!("<text x=\"{x}\" y=\"{y}\" class=\"{class}\" text-anchor=\"{anchor}\">{}</text>", escape(s))
}

fn rect(x: f32, y: f32, w: f32, h: f32, fill: &str, class: &str) -> String {
    let f = if fill.is_empty() { String::new() } else { format!(" fill=\"{fill}\"") };
    format!("<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\"{f} class=\"{class}\"/>")
}

fn line(x1: f32, y1: f32, x2: f32, y2: f32, class: &str) -> String {
    format!("<line x1=\"{x1}\" y1=\"{y1}\" x2=\"{x2}\" y2=\"{y2}\" class=\"{class}\"/>")
}

/// Black or white text, whichever reads better on `bg`.
fn ink(bg: &str) -> &'static str {
    let v = u32::from_str_radix(bg.trim_start_matches('#'), 16).unwrap_or(0);
    let (r, g, b) = ((v >> 16) & 255, (v >> 8) & 255, v & 255);
    if r * 299 + g * 587 + b * 114 > 128_000 { "#000" } else { "#fff" }
}

fn palette(lang: Lang) -> String {
    let mut b = String::new();
    for (i, (rgb, sdk, en, de)) in PALETTE.iter().enumerate() {
        let (col, row) = (i % 8, i / 8);
        let (x, y) = (8.0 + col as f32 * 104.0, 8.0 + row as f32 * 104.0);
        b.push_str(&format!("<rect x=\"{x}\" y=\"{y}\" width=\"96\" height=\"96\" rx=\"8\" fill=\"{rgb}\" class=\"dg-swatch\"/>"));
        let ink = ink(rgb);
        b.push_str(&format!("<text x=\"{}\" y=\"{}\" style=\"fill:{ink}\" class=\"dg-big\" text-anchor=\"start\">{i}</text>", x + 8.0, y + 26.0));
        b.push_str(&format!("<text x=\"{}\" y=\"{}\" style=\"fill:{ink}\" class=\"dg-small\" text-anchor=\"start\">{}</text>", x + 8.0, y + 66.0, escape(if lang == Lang::En { en } else { de })));
        b.push_str(&format!("<text x=\"{}\" y=\"{}\" style=\"fill:{ink}\" class=\"dg-mono dg-small\" text-anchor=\"start\">{sdk}</text>", x + 8.0, y + 86.0));
    }
    svg(840, 216, if lang == Lang::En { "The 16 colours of the C64" } else { "Die 16 Farben des C64" }, &b)
}

fn memory_map(t: T) -> String {
    // What the processor sees when a program starts (`mem::Config::IoKernal`, c64-mem's docs), to
    // scale: 34 units for 4 KB.
    let (x, w, top, k) = (110.0, 330.0, 46.0, 34.0 / 4096.0);
    let y_of = |addr: u32| top + (0x10000 - addr) as f32 * k;
    let mut b = String::new();
    b.push_str(&text(x + w / 2.0, 26.0, t("what the processor sees when your program starts", "was der Prozessor sieht, wenn Ihr Programm startet"), "dg-head", "middle"));
    let region = |b: &mut String, from: u32, to: u32, fill: &str, s1: &str, s2: &str, s3: &str| {
        let (y, h) = (y_of(to), (to - from) as f32 * k);
        b.push_str(&rect(x, y, w, h, fill, "dg-block"));
        let lines: Vec<&str> = [s1, s2, s3].into_iter().filter(|s| !s.is_empty()).collect();
        let first = y + h / 2.0 - (lines.len() as f32 - 1.0) * 8.0 + 4.0;
        for (i, l) in lines.iter().enumerate() {
            b.push_str(&text(x + w / 2.0, first + i as f32 * 16.0, l, if i == 0 { "dg-text" } else { "dg-small dg-muted" }, "middle"));
        }
    };
    region(&mut b, 0xE000, 0x10000, "#c9c0f0", t("KERNAL ROM", "KERNAL-ROM"), t("load, save, keyboard, screen", "Laden, Speichern, Tastatur, Bildschirm"), "");
    region(&mut b, 0xD000, 0xE000, "#f7c98b", t("the chips: VIC $D000 · SID $D400", "die Chips: VIC $D000 · SID $D400"), t("colour RAM $D800 · CIAs $DC00, $DD00", "Farb-RAM $D800 · CIAs $DC00, $DD00"), "");
    region(&mut b, 0x0800, 0xD000, "#e2f0d9", t("your program, its variables and its stack: 50 KB", "Ihr Programm, seine Variablen und sein Stack: 50 KB"), "", "");
    region(&mut b, 0x0000, 0x0800, "#fde2e2", "", "", "");
    // The program from below, the stack from above.
    let (mid, py, sy) = (x + w / 2.0, y_of(0x0801), y_of(0xD000));
    b.push_str(&text(mid, py - 14.0, t("↑ the program, from $0801 up", "↑ das Programm, ab $0801 aufwärts"), "dg-small", "middle"));
    b.push_str(&text(mid, sy + 22.0, t("↓ the stack, from $D000 down (mem::stack_top)", "↓ der Stack, ab $D000 abwärts (mem::stack_top)"), "dg-small", "middle"));
    // Addresses every 4 KB.
    for a in (0..=0x10000u32).step_by(0x1000) {
        let y = y_of(a);
        let label = if a == 0x10000 { "$FFFF".to_string() } else { format!("${a:04X}") };
        b.push_str(&line(x - 6.0, y, x, y, "dg-strong"));
        b.push_str(&text(x - 10.0, y + 4.0, &label, "dg-mono dg-small dg-muted", "end"));
    }
    // What lies below the ROM and the chips, and BASIC.
    let rx = x + w + 30.0;
    let note = |b: &mut String, at: u32, s1: &str, s2: &str| {
        let y = y_of(at);
        b.push_str(&line(x + w, y, rx - 6.0, y, "dg-arrow"));
        b.push_str(&text(rx, y - 2.0, s1, "dg-text", "start"));
        b.push_str(&text(rx, y + 14.0, s2, "dg-small dg-muted", "start"));
    };
    note(&mut b, 0xF000, t("RAM below it, 8 KB:", "RAM darunter, 8 KB:"), t("mem::prepare!(mem::Config::Io), mem::claim_under_kernal", "mem::prepare!(mem::Config::Io), mem::claim_under_kernal"));
    note(&mut b, 0xD800, t("RAM below them, 4 KB:", "RAM darunter, 4 KB:"), t("mem::with(mem::Config::AllRam, ..)", "mem::with(mem::Config::AllRam, ..)"));
    note(&mut b, 0xB000, t("BASIC's ROM was here: switched off,", "Hier war das ROM von BASIC: abgeschaltet,"), t("it comes back when the program ends", "es kommt zurück, wenn das Programm endet"));
    note(&mut b, 0x0400, t("$0000 zero page · $0100 the processor's stack", "$0000 Zero Page · $0100 Stack des Prozessors"), t("$0400 the screen's characters", "$0400 die Zeichen des Bildschirms"));
    let bottom = y_of(0);
    b.push_str(&text(rx, bottom - 60.0, t("Writes always go to the RAM below a ROM;", "Schreiben geht immer ins RAM unter einem ROM;"), "dg-small dg-muted", "start"));
    b.push_str(&text(rx, bottom - 44.0, t("reads see the ROM while it is switched on.", "Lesen sieht das ROM, solange es eingeschaltet ist."), "dg-small dg-muted", "start"));
    svg((rx + 330.0) as u32, (bottom + 12.0) as u32, t("The C64's 64 KB of memory", "Die 64 KB Speicher des C64"), &b)
}

fn screen(t: T) -> String {
    // A PAL picture as VICE shows it: 384 × 272 dots, the screen 320 × 200 inside, at (32, 35).
    let (s, ox, oy) = (1.6, 40.0, 30.0);
    let mut b = String::new();
    b.push_str(&rect(ox, oy, 384.0 * s, 272.0 * s, "#6c5eb5", "dg-block"));
    let (sx, sy) = (ox + 32.0 * s, oy + 35.0 * s);
    b.push_str(&rect(sx, sy, 320.0 * s, 200.0 * s, "#352879", "dg-block"));
    // The grid of characters: every 5th row and column a line.
    for c in (0..=40).step_by(5) {
        let x = sx + c as f32 * 8.0 * s;
        b.push_str(&line(x, sy, x, sy + 200.0 * s, "dg-grid"));
        if c < 40 {
            b.push_str(&text(x + 2.0, sy - 6.0, &c.to_string(), "dg-small dg-onblue", "start"));
        }
    }
    for r in (0..=25).step_by(5) {
        let y = sy + r as f32 * 8.0 * s;
        b.push_str(&line(sx, y, sx + 320.0 * s, y, "dg-grid"));
        if r < 25 {
            b.push_str(&text(sx - 6.0, y + 12.0, &r.to_string(), "dg-small dg-onblue", "end"));
        }
    }
    // One character, its place and its address.
    let (cc, cr) = (12u16, 6u16);
    b.push_str(&rect(sx + cc as f32 * 8.0 * s, sy + cr as f32 * 8.0 * s, 8.0 * s, 8.0 * s, "#b8c76f", "dg-mark"));
    let addr = 0x0400 + 40 * cr + cc;
    b.push_str(&text(sx + (cc as f32 + 1.6) * 8.0 * s, sy + (cr as f32 + 0.8) * 8.0 * s, &format!("{} {cc}, {} {cr}: ${addr:04X} = $0400 + 40 × {cr} + {cc}", t("column", "Spalte"), t("row", "Zeile")), "dg-text dg-onblue", "start"));
    // A sprite in the top left corner and one in the bottom right.
    let sprite = |b: &mut String, x: f32, y: f32, label: &str, below: bool| {
        let (px, py) = (ox + (x - 24.0 + 32.0) * s, oy + (y + 1.0 - 50.0 + 35.0) * s);
        b.push_str(&format!("<rect x=\"{px}\" y=\"{py}\" width=\"{}\" height=\"{}\" class=\"dg-sprite\"/>", 24.0 * s, 21.0 * s));
        let ty = if below { py + 21.0 * s + 16.0 } else { py - 6.0 };
        b.push_str(&text(px, ty, label, "dg-mono dg-small dg-onblue", "start"));
    };
    sprite(&mut b, 24.0, 50.0, t("sprite at x 24, y 50", "Sprite bei x 24, y 50"), true);
    sprite(&mut b, 320.0, 229.0, t("x 320, y 229", "x 320, y 229"), true);
    // Raster lines and sizes on the side.
    let rx = ox + 384.0 * s + 14.0;
    b.push_str(&text(rx, sy + 4.0, t("line 51", "Zeile 51"), "dg-small", "start"));
    b.push_str(&text(rx, sy + 200.0 * s, t("line 250", "Zeile 250"), "dg-small", "start"));
    b.push_str(&text(rx, sy + 100.0 * s - 6.0, t("the screen:", "der Bildschirm:"), "dg-small dg-muted", "start"));
    b.push_str(&text(rx, sy + 100.0 * s + 10.0, t("40 × 25 characters", "40 × 25 Zeichen"), "dg-small dg-muted", "start"));
    b.push_str(&text(rx, sy + 100.0 * s + 26.0, t("320 × 200 dots", "320 × 200 Punkte"), "dg-small dg-muted", "start"));
    b.push_str(&text(ox + 192.0 * s, oy + 272.0 * s + 22.0, t("The border (vic::BORDER) around it; sprites can fly into it.", "Der Rahmen (vic::BORDER) darum; Sprites können hineinfliegen."), "dg-small dg-muted", "middle"));
    svg((rx + 160.0) as u32, (oy + 272.0 * s + 34.0) as u32, t("The screen: characters, addresses, sprite places, raster lines", "Der Bildschirm: Zeichen, Adressen, Sprite-Orte, Rasterzeilen"), &b)
}

fn frame(t: T) -> String {
    // A PAL picture's 312 lines from top to bottom, to scale.
    let (x, top, k) = (150.0, 30.0, 1.4);
    let mut b = String::new();
    let band = |b: &mut String, from: u16, to: u16, fill: &str, s: &str| {
        let (y, h) = (top + from as f32 * k, (to - from) as f32 * k);
        b.push_str(&rect(x, y, 260.0, h, fill, "dg-block"));
        b.push_str(&text(x + 130.0, y + h / 2.0 + 5.0, s, "dg-text", "middle"));
        b.push_str(&text(x - 10.0, y + 10.0, &from.to_string(), "dg-mono dg-small dg-muted", "end"));
    };
    band(&mut b, 0, 51, "#c9c0f0", t("upper border", "oberer Rahmen"));
    band(&mut b, 51, 251, "#a9b4f5", t("the screen: lines 51 to 250", "der Bildschirm: Zeilen 51 bis 250"));
    band(&mut b, 251, 312, "#c9c0f0", t("lower border, then back to the top", "unterer Rahmen, dann wieder nach oben"));
    b.push_str(&text(x - 10.0, top + 312.0 * k, "311", "dg-mono dg-small dg-muted", "end"));
    // Bad lines: every 8th line in the screen.
    for l in (51..251).step_by(8) {
        let y = top + (l as f32 + 0.0) * k;
        b.push_str(&line(x + 262.0, y, x + 276.0, y, "dg-bad"));
    }
    let rx = x + 290.0;
    b.push_str(&text(rx, top + 70.0 * k, t("A bad line every 8 lines:", "Alle 8 Zeilen eine Bad Line:"), "dg-small", "start"));
    b.push_str(&text(rx, top + 70.0 * k + 16.0, t("the VIC reads the next row of", "der VIC liest die nächste Zeile"), "dg-small dg-muted", "start"));
    b.push_str(&text(rx, top + 70.0 * k + 32.0, t("characters and takes about 40", "Zeichen und nimmt dem Prozessor"), "dg-small dg-muted", "start"));
    b.push_str(&text(rx, top + 70.0 * k + 48.0, t("of the processor's 63 cycles.", "etwa 40 seiner 63 Takte."), "dg-small dg-muted", "start"));
    b.push_str(&text(rx, top + 270.0 * k, t("PAL: 312 lines × 63 cycles,", "PAL: 312 Zeilen × 63 Takte,"), "dg-small", "start"));
    b.push_str(&text(rx, top + 270.0 * k + 16.0, t("50 pictures a second.", "50 Bilder pro Sekunde."), "dg-small", "start"));
    b.push_str(&text(rx, top + 270.0 * k + 34.0, t("NTSC: 263 × 65, 60 a second.", "NTSC: 263 × 65, 60 pro Sekunde."), "dg-small dg-muted", "start"));
    b.push_str(&text(x + 130.0, 18.0, t("one picture, line by line (vic::raster_line)", "ein Bild, Zeile für Zeile (vic::raster_line)"), "dg-head", "middle"));
    svg(700, (top + 312.0 * k + 16.0) as u32, t("A PAL picture's 312 lines", "Die 312 Zeilen eines PAL-Bildes"), &b)
}

fn raster_line(t: T) -> String {
    // Cycles 1 to 63 of a PAL line (counted as in Christian Bauer's VIC article), twice: a normal
    // line and a bad line.
    let (x0, cw, ch) = (110.0, 11.0, 30.0);
    let mut b = String::new();
    let row = |b: &mut String, y: f32, label: &str, bad: bool| {
        b.push_str(&text(x0 - 10.0, y + 20.0, label, "dg-text", "end"));
        for c in 1..=63u16 {
            let x = x0 + (c - 1) as f32 * cw;
            let fill = if (58..=63).contains(&c) || (1..=10).contains(&c) {
                "#f7c98b"
            } else if bad && (15..=54).contains(&c) {
                "#f3a6a6"
            } else if bad && (12..=14).contains(&c) {
                "#f9d2d2"
            } else {
                "#bfe3b4"
            };
            b.push_str(&rect(x, y, cw - 1.0, ch, fill, "dg-cell"));
        }
    };
    row(&mut b, 30.0, t("normal line", "normale Zeile"), false);
    row(&mut b, 80.0, "bad line", true);
    for c in [1u16, 10, 15, 54, 58, 63] {
        let x = x0 + (c - 1) as f32 * cw + cw / 2.0;
        b.push_str(&text(x, 24.0, &c.to_string(), "dg-mono dg-small dg-muted", "middle"));
    }
    let key = |b: &mut String, y: f32, fill: &str, s: &str| {
        b.push_str(&rect(x0, y, 14.0, 14.0, fill, "dg-cell"));
        b.push_str(&text(x0 + 22.0, y + 12.0, s, "dg-small", "start"));
    };
    key(&mut b, 130.0, "#bfe3b4", t("the processor runs", "der Prozessor arbeitet"));
    key(&mut b, 152.0, "#f7c98b", t("for sprites: 2 cycles for each sprite shown in this line (0 to 2 at the end, 3 to 7 at the start); without sprites the processor runs", "für Sprites: 2 Takte für jedes Sprite in dieser Zeile (0 bis 2 am Ende, 3 bis 7 am Anfang); ohne Sprites arbeitet der Prozessor"));
    key(&mut b, 174.0, "#f9d2d2", t("cycles 12 to 14: the processor stops at its next read", "Takte 12 bis 14: der Prozessor hält beim nächsten Lesen an"));
    key(&mut b, 196.0, "#f3a6a6", t("cycles 15 to 54: the VIC reads 40 characters and their colours", "Takte 15 bis 54: der VIC liest 40 Zeichen und ihre Farben"));
    svg((x0 + 63.0 * cw + 10.0) as u32, 220, t("The 63 cycles of a PAL raster line", "Die 63 Takte einer PAL-Rasterzeile"), &b)
}

fn vic_banks(t: T) -> String {
    let mut b = String::new();
    let (x, w, top, h) = (80.0, 150.0, 40.0, 80.0);
    b.push_str(&text(370.0, 22.0, t("The VIC sees 16 KB at a time: one of four banks (vic::set_bank)", "Der VIC sieht 16 KB auf einmal: eine von vier Bänken (vic::set_bank)"), "dg-head", "middle"));
    let banks = [
        ("Bank::B3", "$C000–$FFFF", t("no character ROM", "kein Zeichensatz-ROM"), false),
        ("Bank::B2", "$8000–$BFFF", t("character ROM at $9000", "Zeichensatz-ROM bei $9000"), true),
        ("Bank::B1", "$4000–$7FFF", t("no character ROM", "kein Zeichensatz-ROM"), false),
        ("Bank::B0", "$0000–$3FFF", t("character ROM at $1000 · at the start", "Zeichensatz-ROM bei $1000 · beim Start"), true),
    ];
    for (i, (name, range, about, rom)) in banks.iter().enumerate() {
        let y = top + i as f32 * (h + 10.0);
        let fill = if i == 3 { "#a9b4f5" } else { "#d9d4f5" };
        b.push_str(&format!("<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"6\" fill=\"{fill}\" class=\"dg-block\"/>"));
        if *rom {
            b.push_str(&format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"#f7c98b\" class=\"dg-block\"/>", x, y + h / 4.0 * 2.0, w, h / 4.0));
        }
        b.push_str(&text(x + w / 2.0, y + 18.0, name, "dg-mono dg-text", "middle"));
        b.push_str(&text(x + w / 2.0, y + 34.0, range, "dg-mono dg-small", "middle"));
        b.push_str(&text(x + w + 20.0, y + h / 2.0 + 5.0, about, "dg-text", "start"));
    }
    let y = top + 4.0 * (h + 10.0) + 10.0;
    b.push_str(&text(x, y, t("In a bank: the screen (1 KB), a character set (2 KB) or a bitmap (8 KB), and the sprites' shapes (64 bytes each).", "In einer Bank: der Bildschirm (1 KB), ein Zeichensatz (2 KB) oder eine Bitmap (8 KB) und die Formen der Sprites (je 64 Bytes)."), "dg-small dg-muted", "start"));
    b.push_str(&text(x, y + 18.0, t("Where the character ROM shows, the VIC sees it instead of RAM; the processor sees the RAM.", "Wo das Zeichensatz-ROM erscheint, sieht der VIC es statt des RAM; der Prozessor sieht das RAM."), "dg-small dg-muted", "start"));
    svg(740, (y + 32.0) as u32, t("The VIC's four banks", "Die vier Bänke des VIC"), &b)
}

/// A glyph of our own (not from Commodore's character ROM): a little ship.
const GLYPH: [u8; 8] = [0x18, 0x3C, 0x7E, 0xDB, 0xFF, 0x24, 0x5A, 0xA5];

fn character(t: T) -> String {
    let (x0, y0, c) = (60.0, 40.0, 30.0);
    let mut b = String::new();
    b.push_str(&text(x0 + 4.0 * c, 24.0, t("8 × 8 dots, one byte for each row", "8 × 8 Punkte, ein Byte pro Zeile"), "dg-head", "middle"));
    for (r, byte) in GLYPH.iter().enumerate() {
        for bit in 0..8 {
            let on = byte & (0x80 >> bit) != 0;
            let fill = if on { "#70a4b2" } else { "#352879" };
            b.push_str(&rect(x0 + bit as f32 * c, y0 + r as f32 * c, c - 2.0, c - 2.0, fill, "dg-cell"));
        }
        let y = y0 + r as f32 * c + 20.0;
        b.push_str(&text(x0 + 8.0 * c + 16.0, y, &format!("%{byte:08b}"), "dg-mono dg-text", "start"));
        b.push_str(&text(x0 + 8.0 * c + 140.0, y, &format!("${byte:02X}"), "dg-mono dg-text", "start"));
        b.push_str(&text(x0 + 8.0 * c + 196.0, y, &format!("{byte}"), "dg-mono dg-small dg-muted", "start"));
    }
    for bit in 0..8 {
        b.push_str(&text(x0 + bit as f32 * c + c / 2.0 - 1.0, y0 + 8.0 * c + 16.0, &format!("{}", 7 - bit), "dg-mono dg-small dg-muted", "middle"));
    }
    b.push_str(&text(x0 + 4.0 * c, y0 + 8.0 * c + 34.0, t("bit 7 is the left dot", "Bit 7 ist der linke Punkt"), "dg-small dg-muted", "middle"));
    // Multicolour: the same byte as four pairs.
    let mx = x0 + 8.0 * c + 270.0;
    b.push_str(&text(mx + 2.0 * c, 24.0, t("multicolour: pairs of bits", "Mehrfarbig: Bitpaare"), "dg-head", "middle"));
    let colors = ["#352879", "#68372b", "#b8c76f", "#70a4b2"];
    for (r, byte) in GLYPH.iter().enumerate() {
        for p in 0..4 {
            let v = (byte >> (6 - 2 * p)) & 3;
            b.push_str(&rect(mx + p as f32 * c, y0 + r as f32 * c, c - 2.0, c - 2.0, colors[v as usize], "dg-cell"));
        }
    }
    let keys = [
        ("00", t("background ($D021)", "Hintergrund ($D021)")),
        ("01", t("background 1 ($D022)", "Hintergrund 1 ($D022)")),
        ("10", t("background 2 ($D023)", "Hintergrund 2 ($D023)")),
        ("11", t("colour RAM (colours 0 to 7)", "Farb-RAM (Farben 0 bis 7)")),
    ];
    for (i, (bits, s)) in keys.iter().enumerate() {
        let y = y0 + 4.0 * c + 20.0 + i as f32 * 22.0;
        b.push_str(&rect(mx + 4.0 * c + 16.0, y - 13.0, 16.0, 16.0, colors[i], "dg-cell"));
        b.push_str(&text(mx + 4.0 * c + 40.0, y, &format!("{bits}  {s}"), "dg-small", "start"));
    }
    b.push_str(&text(mx + 2.0 * c, y0 + 8.0 * c + 16.0, t("4 dots, each twice as wide", "4 Punkte, jeder doppelt so breit"), "dg-small dg-muted", "middle"));
    svg((mx + 4.0 * c + 250.0) as u32, (y0 + 8.0 * c + 46.0) as u32, t("How a character is made", "Wie ein Zeichen aufgebaut ist"), &b)
}

fn sprite(t: T) -> String {
    // A ball, 24 × 21: the rows as the program writes them.
    let rows: Vec<u32> = (0..21)
        .map(|r: i32| {
            let mut v = 0u32;
            for x in 0..24i32 {
                let (dx, dy) = (x * 2 - 23, r * 2 - 20);
                if dx * dx + dy * dy <= 20 * 20 {
                    v |= 1 << (23 - x);
                }
            }
            v
        })
        .collect();
    let (x0, y0, c) = (40.0, 40.0, 16.0);
    let mut b = String::new();
    b.push_str(&text(x0 + 12.0 * c, 24.0, t("24 × 21 dots: 3 bytes for each of 21 rows = 63 bytes", "24 × 21 Punkte: 3 Bytes für jede der 21 Zeilen = 63 Bytes"), "dg-head", "middle"));
    for (r, v) in rows.iter().enumerate() {
        for x in 0..24 {
            let on = v & (1 << (23 - x)) != 0;
            let fill = if on { "#b8c76f" } else { "#1b1828" };
            b.push_str(&rect(x0 + x as f32 * c, y0 + r as f32 * c, c - 1.0, c - 1.0, fill, "dg-cell"));
        }
        for k in 0..3 {
            let byte = (v >> (16 - 8 * k)) & 0xFF;
            b.push_str(&text(x0 + 24.0 * c + 14.0 + k as f32 * 42.0, y0 + r as f32 * c + 12.0, &format!("${byte:02X}"), "dg-mono dg-small", "start"));
        }
        if r % 5 == 0 {
            b.push_str(&text(x0 + 24.0 * c + 146.0, y0 + r as f32 * c + 12.0, &format!("{} {}", t("bytes", "Bytes"), r * 3), "dg-small dg-muted", "start"));
        }
    }
    for k in 0..3 {
        let x = x0 + k as f32 * 8.0 * c;
        b.push_str(&line(x, y0 - 4.0, x, y0 + 21.0 * c + 4.0, "dg-strong"));
    }
    b.push_str(&text(x0 + 12.0 * c, y0 + 21.0 * c + 22.0, t("shape::sprite turns a picture like this, written as text, into the 63 bytes.", "shape::sprite macht aus so einem Bild, als Text geschrieben, die 63 Bytes."), "dg-small dg-muted", "middle"));
    svg((x0 + 24.0 * c + 230.0) as u32, (y0 + 21.0 * c + 36.0) as u32, t("How a sprite is made", "Wie ein Sprite aufgebaut ist"), &b)
}

fn sid_envelope(t: T) -> String {
    let mut b = String::new();
    let (x0, y0, w, h) = (60.0, 40.0, 600.0, 170.0);
    let base = y0 + h;
    let (a, d, s_end, r_end) = (x0 + 80.0, x0 + 200.0, x0 + 420.0, x0 + 560.0);
    let sustain = y0 + h * 0.45;
    b.push_str(&line(x0, base, x0 + w, base, "dg-strong"));
    b.push_str(&line(x0, y0 - 10.0, x0, base, "dg-strong"));
    b.push_str(&format!("<polyline points=\"{x0},{base} {a},{y0} {d},{sustain} {s_end},{sustain} {r_end},{base}\" class=\"dg-curve\"/>"));
    let mid = |p: f32, q: f32| (p + q) / 2.0;
    b.push_str(&text(mid(x0, a), base + 22.0, "attack", "dg-text", "middle"));
    b.push_str(&text(mid(a, d), base + 22.0, "decay", "dg-text", "middle"));
    b.push_str(&text(mid(d, s_end), base + 22.0, "sustain", "dg-text", "middle"));
    b.push_str(&text(mid(s_end, r_end), base + 22.0, "release", "dg-text", "middle"));
    b.push_str(&line(x0, base + 40.0, s_end, base + 40.0, "dg-gate"));
    b.push_str(&text(mid(x0, s_end), base + 56.0, t("gate on: sid::start_note", "Gate an: sid::start_note"), "dg-small", "middle"));
    b.push_str(&text(s_end + 6.0, base + 56.0, t("gate off: sid::stop_note", "Gate aus: sid::stop_note"), "dg-small", "start"));
    b.push_str(&text(x0 - 8.0, y0 + 4.0, "15", "dg-mono dg-small dg-muted", "end"));
    b.push_str(&text(x0 - 8.0, sustain + 4.0, t("sustain", "Sustain"), "dg-small dg-muted", "end"));
    b.push_str(&text(x0 - 8.0, base, "0", "dg-mono dg-small dg-muted", "end"));
    b.push_str(&text(x0 + w / 2.0, 22.0, t("The volume of a note over time", "Die Lautstärke eines Tons über die Zeit"), "dg-head", "middle"));
    // The times, from the SID's data sheet.
    let attack = ["2 ms", "8 ms", "16 ms", "24 ms", "38 ms", "56 ms", "68 ms", "80 ms", "100 ms", "250 ms", "500 ms", "800 ms", "1 s", "3 s", "5 s", "8 s"];
    let decay = ["6 ms", "24 ms", "48 ms", "72 ms", "114 ms", "168 ms", "204 ms", "240 ms", "300 ms", "750 ms", "1.5 s", "2.4 s", "3 s", "9 s", "15 s", "24 s"];
    let ty = base + 86.0;
    b.push_str(&text(x0, ty, t("value", "Wert"), "dg-small dg-muted", "start"));
    b.push_str(&text(x0, ty + 18.0, "attack", "dg-small dg-muted", "start"));
    b.push_str(&text(x0, ty + 36.0, "decay, release", "dg-small dg-muted", "start"));
    for i in 0..16 {
        let x = x0 + 130.0 + i as f32 * 44.0;
        b.push_str(&text(x, ty, &i.to_string(), "dg-mono dg-small", "middle"));
        b.push_str(&text(x, ty + 18.0, attack[i], "dg-small", "middle"));
        b.push_str(&text(x, ty + 36.0, decay[i], "dg-small", "middle"));
    }
    svg(880, (ty + 50.0) as u32, t("The SID's envelope: attack, decay, sustain, release", "Die Hüllkurve des SID: Attack, Decay, Sustain, Release"), &b)
}

/// The flags of a `bitflags!` type, read from its source: (name, mask, its first doc line).
pub fn flags_from_source(source: &str, start_line: usize, type_name: &str) -> Option<(u32, Vec<(String, u32, String)>)> {
    let lines: Vec<&str> = source.lines().collect();
    let from = start_line.saturating_sub(1);
    // A bitflags! block can hold several types, each with long docs.
    let head = lines.iter().enumerate().skip(from).find(|(_, l)| l.contains(&format!("struct {type_name}:")))?.0;
    let width: u32 = match lines[head].split(':').nth(1)?.trim().trim_end_matches('{').trim() {
        "u8" => 8,
        "u16" => 16,
        _ => return None,
    };
    let mut out = Vec::new();
    let mut doc = String::new();
    for l in &lines[head + 1..] {
        let t = l.trim();
        if t == "}" {
            break;
        }
        if let Some(d) = t.strip_prefix("///") {
            if doc.is_empty() {
                doc = d.trim().to_string();
            }
            continue;
        }
        if let Some(rest) = t.strip_prefix("const ") {
            let (name, expr) = rest.split_once('=')?;
            let mask = eval(expr.trim().trim_end_matches(';').trim())?;
            out.push((name.trim().to_string(), mask, std::mem::take(&mut doc)));
        } else if !t.starts_with("#[") && !t.is_empty() {
            doc.clear();
        }
    }
    Some((width, out))
}

/// `1 << 3`, `0b0000_0111`, `0x80`, `12`, and `A | B` of those.
fn eval(e: &str) -> Option<u32> {
    if e.contains('|') {
        return e.split('|').map(|p| eval(p.trim())).sum::<Option<u32>>();
    }
    if let Some((a, b)) = e.split_once("<<") {
        return Some(eval(a.trim())? << eval(b.trim())?);
    }
    let e = e.replace('_', "");
    if let Some(b) = e.strip_prefix("0b") {
        return u32::from_str_radix(b, 2).ok();
    }
    if let Some(h) = e.strip_prefix("0x") {
        return u32::from_str_radix(h, 16).ok();
    }
    e.parse().ok()
}

/// The bits of a set of flags, from the highest to bit 0, each flag over the bits it covers.
/// Its words are the same in English and German.
pub fn flags_svg(width: u32, flags: &[(String, u32, String)]) -> String {
    let cw = if width == 8 { 92.0 } else { 46.0 };
    let (x0, y0, h) = (10.0, 30.0, 46.0);
    let mut b = String::new();
    let col = |bit: u32| x0 + (width - 1 - bit) as f32 * cw;
    for bit in 0..width {
        b.push_str(&text(col(bit) + cw / 2.0, 20.0, &bit.to_string(), "dg-mono dg-small dg-muted", "middle"));
        b.push_str(&rect(col(bit), y0, cw - 2.0, h, "", "dg-unused"));
    }
    // The flags that are single bits or runs of bits; combinations of others are left out.
    let fills = ["#a9b4f5", "#bfe3b4", "#f7c98b", "#f3a6a6", "#c9c0f0", "#a8dde6", "#e8e2a0", "#d6c2a8"];
    let mut used = 0u32;
    let mut k = 0;
    for (name, mask, doc) in flags {
        if *mask == 0 || mask & used != 0 {
            continue;
        }
        let low = mask.trailing_zeros();
        let high = 31 - mask.leading_zeros();
        if (high - low + 1) != mask.count_ones() || high >= width {
            continue;
        }
        used |= mask;
        let (x, w) = (col(high), (high - low + 1) as f32 * cw - 2.0);
        let fill = fills[k % fills.len()];
        k += 1;
        b.push_str(&format!("<g><title>{}</title><rect x=\"{x}\" y=\"{y0}\" width=\"{w}\" height=\"{h}\" rx=\"4\" fill=\"{fill}\" class=\"dg-block\"/>", escape(doc)));
        let size = if name.len() as f32 * 8.0 > w { "dg-mono dg-tiny" } else { "dg-mono dg-small" };
        b.push_str(&format!("{}</g>", text(x + w / 2.0, y0 + h / 2.0 + 4.0, name, &format!("{size} dg-ink"), "middle")));
    }
    svg((x0 * 2.0 + width as f32 * cw) as u32, (y0 + h + 6.0) as u32, "Bits", &b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_named_diagram_in_both_languages() {
        for n in NAMES {
            for lang in [Lang::En, Lang::De] {
                let s = named(n, lang).unwrap();
                assert!(s.starts_with("<svg") && s.ends_with("</svg>"), "{n}");
                assert!(!s.contains("NaN"), "{n}");
            }
        }
        assert!(named("nothing", Lang::En).is_none());
    }

    #[test]
    fn flags_from_a_bitflags_block() {
        let src = "bitflags! {\n    /// doc\n    pub struct Control1: u8 {\n        /// Fine scroll.\n        const YSCROLL = 0b0000_0111;\n        /// 25 rows.\n        const ROWS25 = 1 << 3;\n        const BOTH = 0x08 | 1 << 4;\n    }\n}\n";
        let (w, f) = flags_from_source(src, 3, "Control1").unwrap();
        assert_eq!(w, 8);
        assert_eq!(f, vec![("YSCROLL".into(), 7, "Fine scroll.".into()), ("ROWS25".into(), 8, "25 rows.".into()), ("BOTH".into(), 0x18, String::new())]);
        let svg = flags_svg(w, &f);
        assert!(svg.contains(">YSCROLL<") && svg.contains(">ROWS25<"));
        // A combination of bits other flags have is left out.
        assert!(!svg.contains(">BOTH<"));
    }

    #[test]
    fn api_pages_and_captions() {
        for (_, names) in ON_API_PAGES {
            for n in *names {
                assert!(NAMES.contains(n), "{n}");
            }
        }
        for n in NAMES {
            assert!(!caption(n, Lang::En).is_empty() && !caption(n, Lang::De).is_empty(), "{n}");
        }
    }

    #[test]
    fn palette_ink() {
        assert_eq!(ink("#ffffff"), "#000");
        assert_eq!(ink("#352879"), "#fff");
    }
}

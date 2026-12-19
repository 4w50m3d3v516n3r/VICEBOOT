//! Syntax colours for the site's code blocks (ADR 0080): Rust, 6502 assembly (ca65 and llvm-mos
//! style), TOML, shell lines and plain text. Each token becomes `<span class="…">`; the CSS gives the
//! colours. Unknown languages are `None`, which the Markdown renderer reports.

use super::markdown::escape;

/// `code` in `lang` as HTML for the inside of `<pre><code>`.
pub fn highlight(lang: &str, code: &str) -> Option<String> {
    match lang {
        "rust" | "rs" => Some(rust(code)),
        "asm" | "s" | "6502" | "ca65" => Some(asm(code)),
        "toml" => Some(toml(code)),
        "sh" | "bash" | "shell" | "console" | "powershell" | "ps" => Some(shell(code)),
        "text" | "txt" | "" | "plain" | "basic" => Some(escape(code)),
        _ => None,
    }
}

fn span(class: &str, s: &str) -> String {
    format!("<span class=\"{class}\">{}</span>", escape(s))
}

const RUST_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in",
    "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true",
    "type", "unsafe", "use", "where", "while", "union",
];

const RUST_TYPES: &[&str] = &["u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize", "bool", "char", "str", "f32", "f64"];

fn rust(code: &str) -> String {
    let c: Vec<char> = code.chars().collect();
    let mut o = String::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        let rest = |k: usize| c.get(i + k).copied().unwrap_or('\0');
        // Comments.
        if ch == '/' && rest(1) == '/' {
            let end = c[i..].iter().position(|&x| x == '\n').map_or(c.len(), |p| i + p);
            let s: String = c[i..end].iter().collect();
            let class = if s.starts_with("///") || s.starts_with("//!") { "cd" } else { "c" };
            o.push_str(&span(class, &s));
            i = end;
            continue;
        }
        if ch == '/' && rest(1) == '*' {
            let mut end = i + 2;
            while end + 1 < c.len() && !(c[end] == '*' && c[end + 1] == '/') {
                end += 1;
            }
            end = (end + 2).min(c.len());
            o.push_str(&span("c", &c[i..end].iter().collect::<String>()));
            i = end;
            continue;
        }
        // Byte strings and raw strings: b"…", r"…", r#"…"#, br"…".
        if (ch == 'b' || ch == 'r') && (i == 0 || !is_ident(c[i - 1])) {
            let mut j = i;
            if c[j] == 'b' {
                j += 1;
            }
            let raw = c.get(j) == Some(&'r');
            if raw {
                j += 1;
            }
            let hashes = c[j..].iter().take_while(|&&x| x == '#').count();
            if c.get(j + hashes) == Some(&'"') && (raw || j > i) {
                let start = j + hashes + 1;
                let mut end = start;
                loop {
                    if end >= c.len() {
                        break;
                    }
                    if c[end] == '\\' && !raw {
                        end += 2;
                        continue;
                    }
                    if c[end] == '"' && c[end + 1..].iter().take(hashes).filter(|&&x| x == '#').count() == hashes {
                        end += 1 + hashes;
                        break;
                    }
                    end += 1;
                }
                let end = end.min(c.len());
                o.push_str(&span("s", &c[i..end].iter().collect::<String>()));
                i = end;
                continue;
            }
        }
        // Strings.
        if ch == '"' {
            let mut end = i + 1;
            while end < c.len() && c[end] != '"' {
                if c[end] == '\\' {
                    end += 1;
                }
                end += 1;
            }
            let end = (end + 1).min(c.len());
            o.push_str(&span("s", &c[i..end].iter().collect::<String>()));
            i = end;
            continue;
        }
        // Characters and lifetimes.
        if ch == '\'' {
            if rest(1) == '\\' {
                let end = c[i + 2..].iter().position(|&x| x == '\'').map_or(c.len(), |p| i + 3 + p);
                o.push_str(&span("s", &c[i..end].iter().collect::<String>()));
                i = end;
                continue;
            }
            if rest(2) == '\'' {
                o.push_str(&span("s", &c[i..i + 3].iter().collect::<String>()));
                i += 3;
                continue;
            }
            if is_ident(rest(1)) {
                let end = i + 1 + c[i + 1..].iter().take_while(|&&x| is_ident(x)).count();
                o.push_str(&span("l", &c[i..end].iter().collect::<String>()));
                i = end;
                continue;
            }
        }
        // Attributes.
        if ch == '#' && (rest(1) == '[' || (rest(1) == '!' && rest(2) == '[')) {
            let mut depth = 0;
            let mut end = i;
            while end < c.len() {
                match c[end] {
                    '[' => depth += 1,
                    ']' => {
                        depth -= 1;
                        if depth == 0 {
                            end += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                end += 1;
            }
            o.push_str(&span("a", &c[i..end].iter().collect::<String>()));
            i = end;
            continue;
        }
        // Numbers: 0x…, 0b…, 1_000, 1.5, with a type suffix.
        if ch.is_ascii_digit() && (i == 0 || !is_ident(c[i - 1])) {
            let mut end = i;
            while end < c.len() && (c[end].is_ascii_alphanumeric() || c[end] == '_' || (c[end] == '.' && c.get(end + 1).is_some_and(char::is_ascii_digit))) {
                end += 1;
            }
            o.push_str(&span("n", &c[i..end].iter().collect::<String>()));
            i = end;
            continue;
        }
        // Words.
        if is_ident(ch) {
            let end = i + c[i..].iter().take_while(|&&x| is_ident(x)).count();
            let w: String = c[i..end].iter().collect();
            let next = c.get(end).copied().unwrap_or('\0');
            let class = if RUST_KEYWORDS.contains(&w.as_str()) {
                "k"
            } else if RUST_TYPES.contains(&w.as_str()) {
                "t"
            } else if next == '!' && c.get(end + 1) != Some(&'=') {
                "m"
            } else if w.chars().all(|x| x.is_ascii_uppercase() || x.is_ascii_digit() || x == '_') && w.chars().any(|x| x.is_ascii_uppercase()) && w.len() > 1 {
                "cn"
            } else if w.starts_with(|x: char| x.is_ascii_uppercase()) {
                "t"
            } else if next == '(' || (next == ':' && c.get(end + 1) == Some(&':') && c.get(end + 2) == Some(&'<')) {
                "f"
            } else {
                ""
            };
            if class.is_empty() {
                o.push_str(&escape(&w));
            } else if class == "m" {
                o.push_str(&span("m", &format!("{w}!")));
                i = end + 1;
                continue;
            } else {
                o.push_str(&span(class, &w));
            }
            i = end;
            continue;
        }
        o.push_str(&escape(&ch.to_string()));
        i += 1;
    }
    o
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The 6502's 56 instructions and the illegal ones the docs name.
const MNEMONICS: &[&str] = &[
    "adc", "and", "asl", "bcc", "bcs", "beq", "bit", "bmi", "bne", "bpl", "brk", "bvc", "bvs", "clc", "cld", "cli", "clv", "cmp", "cpx",
    "cpy", "dec", "dex", "dey", "eor", "inc", "inx", "iny", "jmp", "jsr", "lda", "ldx", "ldy", "lsr", "nop", "ora", "pha", "php", "pla",
    "plp", "rol", "ror", "rti", "rts", "sbc", "sec", "sed", "sei", "sta", "stx", "sty", "tax", "tay", "tsx", "txa", "txs", "tya", "lax",
    "sax", "dcp", "isc", "slo", "rla", "sre", "rra", "anc", "alr", "arr", "sbx",
];

fn asm(code: &str) -> String {
    let mut o = String::new();
    for (n, line) in code.split('\n').enumerate() {
        if n > 0 {
            o.push('\n');
        }
        let (body, comment) = match line.find(';') {
            Some(p) => (&line[..p], Some(&line[p..])),
            None => (line, None),
        };
        let c: Vec<char> = body.chars().collect();
        let mut i = 0;
        while i < c.len() {
            let ch = c[i];
            if ch == '$' || ch == '%' || ch.is_ascii_digit() {
                let end = i + 1 + c[i + 1..].iter().take_while(|x| x.is_ascii_hexdigit()).count();
                o.push_str(&span("n", &c[i..end].iter().collect::<String>()));
                i = end;
                continue;
            }
            if ch == '"' {
                let end = c[i + 1..].iter().position(|&x| x == '"').map_or(c.len(), |p| i + 2 + p);
                o.push_str(&span("s", &c[i..end].iter().collect::<String>()));
                i = end;
                continue;
            }
            if ch == '.' || is_ident(ch) {
                let end = i + 1 + c[i + 1..].iter().take_while(|&&x| is_ident(x) || x == '.' || x == '@').count();
                let w: String = c[i..end].iter().collect();
                let class = if w.starts_with('.') {
                    "a"
                } else if MNEMONICS.contains(&w.to_lowercase().as_str()) {
                    "k"
                } else if c.get(end) == Some(&':') {
                    "f"
                } else {
                    ""
                };
                o.push_str(&if class.is_empty() { escape(&w) } else { span(class, &w) });
                i = end;
                continue;
            }
            if ch == '#' {
                o.push_str(&span("op", "#"));
                i += 1;
                continue;
            }
            o.push_str(&escape(&ch.to_string()));
            i += 1;
        }
        if let Some(cm) = comment {
            o.push_str(&span("c", cm));
        }
    }
    o
}

fn toml(code: &str) -> String {
    let mut o = String::new();
    for (n, line) in code.split('\n').enumerate() {
        if n > 0 {
            o.push('\n');
        }
        let t = line.trim_start();
        if t.starts_with('#') {
            o.push_str(&span("c", line));
        } else if t.starts_with('[') {
            o.push_str(&span("a", line));
        } else if let Some(p) = line.find('=') {
            o.push_str(&span("f", &line[..p]));
            o.push('=');
            let v = &line[p + 1..];
            o.push_str(&if v.trim_start().starts_with('"') { span("s", v) } else { span("n", v) });
        } else {
            o.push_str(&escape(line));
        }
    }
    o
}

fn shell(code: &str) -> String {
    let mut o = String::new();
    for (n, line) in code.split('\n').enumerate() {
        if n > 0 {
            o.push('\n');
        }
        if line.trim_start().starts_with('#') {
            o.push_str(&span("c", line));
            continue;
        }
        // The command word gets a colour; the rest stays plain.
        let t = line.trim_start();
        let lead = &line[..line.len() - t.len()];
        let (cmd, rest) = t.split_once(' ').unwrap_or((t, ""));
        o.push_str(&escape(lead));
        o.push_str(&span("f", cmd));
        if !t.is_empty() && t.contains(' ') {
            o.push(' ');
            o.push_str(&escape(rest));
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_tokens() {
        let h = rust("let x: u8 = 0x10; // ten\nvic::BORDER.write(Color::Black); println!(\"{}\", 'a');");
        assert!(h.contains("<span class=\"k\">let</span>"));
        assert!(h.contains("<span class=\"t\">u8</span>"));
        assert!(h.contains("<span class=\"n\">0x10</span>"));
        assert!(h.contains("<span class=\"c\">// ten</span>"));
        assert!(h.contains("<span class=\"cn\">BORDER</span>"));
        assert!(h.contains("<span class=\"f\">write</span>"));
        assert!(h.contains("<span class=\"t\">Color</span>"));
        assert!(h.contains("<span class=\"m\">println!</span>"));
        assert!(h.contains("<span class=\"s\">&quot;{}&quot;</span>"));
        assert!(h.contains("<span class=\"s\">'a'</span>"));
    }

    #[test]
    fn rust_lifetimes_attributes_raw_strings() {
        let h = rust("#[inline] fn f<'a>(s: &'a str) -> &'a [u8] { b\"x\"; r#\"y\"# }");
        assert!(h.contains("<span class=\"a\">#[inline]</span>"));
        assert!(h.contains("<span class=\"l\">'a</span>"));
        assert!(h.contains("<span class=\"s\">b&quot;x&quot;</span>"));
        assert!(h.contains("<span class=\"s\">r#&quot;y&quot;#</span>"));
    }

    #[test]
    fn the_text_stays_the_same() {
        let src = "fn main() { let s = \"a<b\"; x /* y */ = 'c'; }\n// end";
        assert_eq!(super::super::markdown::strip_tags(&rust(src)), src);
        let a = "loop: lda #$01 ; one\n  sta $d020\n  .byte 1, %1010";
        assert_eq!(super::super::markdown::strip_tags(&asm(a)), a);
    }

    #[test]
    fn asm_tokens() {
        let h = asm("loop:  lda #$01   ; 2 cycles\n       .byte 0");
        assert!(h.contains("<span class=\"f\">loop</span>"));
        assert!(h.contains("<span class=\"k\">lda</span>"));
        assert!(h.contains("<span class=\"n\">$01</span>"));
        assert!(h.contains("<span class=\"c\">; 2 cycles</span>"));
        assert!(h.contains("<span class=\"a\">.byte</span>"));
    }
}

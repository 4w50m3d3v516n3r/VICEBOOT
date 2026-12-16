//! Reads the C64's screen through VICE's binary monitor. The client itself is
//! `cargo c64`'s: the same code users have.

pub use cargo_c64::monitor::{Bank, Monitor, When};

use crate::util::R;

/// The 25 rows of 40 characters at $0400 as text, all letters as capitals (other codes
/// as '.'). The C64 runs on afterwards.
pub fn screen(m: &mut Monitor) -> R<Vec<String>> {
    let mem = m.read(Bank::Ram, 0x0400, 0x07E7)?;
    m.resume()?;
    Ok(screen_text(&mem))
}

pub fn screen_text(mem: &[u8]) -> Vec<String> {
    mem.chunks(40)
        .take(25)
        .map(|row| {
            row.iter()
                .map(|&c| match c & 0x7F {
                    c @ 1..=26 => (b'A' + c - 1) as char,
                    // Capitals, when the C64 shows small letters, too.
                    c @ (0x20..=0x3F | 0x41..=0x5A) => c as char,
                    _ => '.',
                })
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

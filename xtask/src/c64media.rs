//! Small C64 programs and media for the Phase 9 end-to-end tests (ADR 0018):
//! a PRG with a BASIC stub, a D64 disk image holding it, an 8K CRT cartridge,
//! and a SID tone program. Hand-assembled 6502 code, with the listings next
//! to the bytes. They write to VICE's debug cartridge register ($D7FF) so the
//! emulator exits with a known status: proof that the code ran.

/// `10 SYS 2061` at $0801, machine code from $080D: (load address + bytes).
pub fn prg_with_basic_stub(code: &[u8]) -> Vec<u8> {
    let mut v = vec![0x01, 0x08]; // load address $0801
    // $0801: next line at $080B, line 10, SYS "2061", end of line, end of program.
    v.extend_from_slice(&[0x0B, 0x08, 0x0A, 0x00, 0x9E, b'2', b'0', b'6', b'1', 0x00, 0x00, 0x00]);
    assert_eq!(v.len() - 2, 0x080D - 0x0801);
    v.extend_from_slice(code);
    v
}

/// Writes `status` to the debug cartridge, then loops (at `addr`):
/// `LDA #status / STA $D7FF / JMP *`.
pub fn exit_with(addr: u16, status: u8) -> Vec<u8> {
    let jmp = addr + 5;
    vec![0xA9, status, 0x8D, 0xFF, 0xD7, 0x4C, jmp as u8, (jmp >> 8) as u8]
}

/// A program that exits VICE with `status` (needs `-debugcart`).
pub fn exit_prg(status: u8) -> Vec<u8> {
    prg_with_basic_stub(&exit_with(0x080D, status))
}

/// A program that plays a steady tone on SID voice 1 (triangle, full
/// sustain) at `hz` (PAL clock) and loops forever.
pub fn tone_prg(hz: f64) -> Vec<u8> {
    let f = (hz * 16_777_216.0 / 985_248.0).round() as u16;
    let mut c = Vec::new();
    let mut poke = |addr: u16, val: u8| c.extend_from_slice(&[0xA9, val, 0x8D, addr as u8, (addr >> 8) as u8]); // LDA #val / STA addr
    poke(0xD418, 0x0F); // volume 15, no filter
    poke(0xD400, f as u8); // voice 1 frequency low
    poke(0xD401, (f >> 8) as u8); // high
    poke(0xD405, 0x00); // attack 0, decay 0
    poke(0xD406, 0xF0); // sustain 15, release 0
    poke(0xD404, 0x11); // triangle + gate
    let here = 0x080D + c.len() as u16;
    c.extend_from_slice(&[0x4C, here as u8, (here >> 8) as u8]); // JMP *
    prg_with_basic_stub(&c)
}

/// A program that reads control port 2 and exits VICE with the pressed
/// directions/fire as bits (up 1, down 2, left 4, right 8, fire 16):
/// `SEI / LDA #$FF / STA $DC00` (no keyboard column selected) `/ LDA $DC00 /
/// EOR #$FF / AND #$1F / STA $D7FF / JMP *`.
pub fn joystick_prg() -> Vec<u8> {
    let mut c = vec![0x78, 0xA9, 0xFF, 0x8D, 0x00, 0xDC, 0xAD, 0x00, 0xDC, 0x49, 0xFF, 0x29, 0x1F, 0x8D, 0xFF, 0xD7];
    let here = 0x080D + c.len() as u16;
    c.extend_from_slice(&[0x4C, here as u8, (here >> 8) as u8]);
    prg_with_basic_stub(&c)
}

/// F5: a program that waits for a 1351 mouse on control port 1 to move and
/// its left button (port 1 fire) to be pressed, then exits VICE with 51.
/// ```text
///         SEI
///         LDA #$40      ; CIA1 PA6: SID's POT lines read control port 1
///         STA $DC00
///         LDY #0        ; two 256 x 5 cycle delays: POTX is sampled
/// w1      DEY           ; every 512 cycles
///         BNE w1
///         LDY #0
/// w2      DEY
///         BNE w2
///         LDA $D419     ; POTX: the 1351's X position (bits 6..1)
///         STA $FB
/// loop    LDA $DC01     ; port 1, active low
///         AND #$10      ; fire = left mouse button
///         BNE loop
///         LDA $D419
///         CMP $FB
///         BEQ loop      ; not moved yet
///         LDA #51 / STA $D7FF / JMP *
/// ```
pub fn mouse_prg() -> Vec<u8> {
    let mut c = vec![0x78, 0xA9, 0x40, 0x8D, 0x00, 0xDC];
    c.extend_from_slice(&[0xA0, 0x00, 0x88, 0xD0, 0xFD]); // LDY #0 / w1: DEY / BNE w1
    c.extend_from_slice(&[0xA0, 0x00, 0x88, 0xD0, 0xFD]); // LDY #0 / w2: DEY / BNE w2
    c.extend_from_slice(&[0xAD, 0x19, 0xD4, 0x85, 0xFB]); // LDA $D419 / STA $FB
    c.extend_from_slice(&[0xAD, 0x01, 0xDC, 0x29, 0x10, 0xD0, 0xF9]); // loop: LDA $DC01 / AND #$10 / BNE loop
    c.extend_from_slice(&[0xAD, 0x19, 0xD4, 0xC5, 0xFB, 0xF0, 0xF2]); // LDA $D419 / CMP $FB / BEQ loop
    let here = 0x080D + c.len() as u16;
    c.extend_from_slice(&exit_with(here, 51));
    prg_with_basic_stub(&c)
}

/// Sectors per track on a 35-track 1541 disk.
fn sectors(track: u8) -> u8 {
    match track {
        1..=17 => 21,
        18..=24 => 19,
        25..=30 => 18,
        _ => 17,
    }
}

fn offset(track: u8, sector: u8) -> usize {
    let before: usize = (1..track).map(|t| sectors(t) as usize).sum();
    (before + sector as usize) * 256
}

/// A 35-track D64 image named `disk` with one PRG file `name` holding `prg`
/// (load address included), stored from track 17 sector 0 on.
pub fn d64(disk: &str, name: &str, prg: &[u8]) -> Vec<u8> {
    let mut img = vec![0u8; offset(36, 0)];
    assert_eq!(img.len(), 174_848);
    let mut used: Vec<(u8, u8)> = vec![(18, 0), (18, 1)];
    // File data: 254 bytes per sector, chained.
    let chunks: Vec<&[u8]> = prg.chunks(254).collect();
    assert!(chunks.len() <= sectors(17) as usize, "test program too long");
    for (i, ch) in chunks.iter().enumerate() {
        let o = offset(17, i as u8);
        if i + 1 < chunks.len() {
            img[o] = 17;
            img[o + 1] = i as u8 + 1;
        } else {
            img[o] = 0;
            img[o + 1] = ch.len() as u8 + 1; // index of the last byte used
        }
        img[o + 2..o + 2 + ch.len()].copy_from_slice(ch);
        used.push((17, i as u8));
    }
    // Directory (18/1): one entry.
    let d = offset(18, 1);
    img[d] = 0;
    img[d + 1] = 0xFF;
    img[d + 2] = 0x82; // PRG, closed
    img[d + 3] = 17;
    img[d + 4] = 0;
    pad(&mut img[d + 5..d + 21], name);
    img[d + 30] = chunks.len() as u8;
    img[d + 31] = 0;
    // BAM (18/0).
    let b = offset(18, 0);
    img[b] = 18;
    img[b + 1] = 1;
    img[b + 2] = 0x41; // DOS version 'A'
    for t in 1..=35u8 {
        let e = b + 4 * t as usize;
        let mut map = [0u8; 3];
        let mut free = 0;
        for s in 0..sectors(t) {
            if !used.contains(&(t, s)) {
                map[s as usize / 8] |= 1 << (s % 8);
                free += 1;
            }
        }
        img[e] = free;
        img[e + 1..e + 4].copy_from_slice(&map);
    }
    pad(&mut img[b + 0x90..b + 0xA0], disk);
    img[b + 0xA0] = 0xA0;
    img[b + 0xA1] = 0xA0;
    img[b + 0xA2] = b'V';
    img[b + 0xA3] = b'B';
    img[b + 0xA4] = 0xA0;
    img[b + 0xA5] = b'2';
    img[b + 0xA6] = b'A';
    for x in &mut img[b + 0xA7..b + 0xAB] {
        *x = 0xA0;
    }
    img
}

/// Marks blocks of a D64 image as used until only `left` are free (as the directory
/// shows them: without track 18).
pub fn d64_fill(img: &mut [u8], left: usize) {
    let bam = offset(18, 0);
    let mut free = 0;
    for t in (1..=35u8).filter(|t| *t != 18) {
        let e = bam + 4 * t as usize;
        for s in 0..sectors(t) as usize {
            let bit = 1u8 << (s % 8);
            if img[e + 1 + s / 8] & bit != 0 {
                free += 1;
                if free > left {
                    img[e + 1 + s / 8] &= !bit;
                    img[e] -= 1;
                }
            }
        }
    }
}

/// A file on a D64 image: its type byte (`$81` SEQ, `$82` PRG; without bit 7 it was never
/// closed) and its contents.
pub fn d64_file(img: &[u8], name: &[u8]) -> Option<(u8, Vec<u8>)> {
    let mut want = [0xA0u8; 16];
    want.get_mut(..name.len())?.copy_from_slice(name);
    let chain = |mut t: u8, mut s: u8| {
        let mut v = Vec::new();
        // At most all 683 blocks: a broken chain could be a circle.
        for _ in 0..683 {
            if t == 0 || t > 35 || s >= sectors(t) {
                break;
            }
            let b = &img[offset(t, s)..][..256];
            v.push(b);
            (t, s) = (b[0], b[1]);
        }
        v
    };
    for b in chain(18, 1) {
        for e in b.chunks_exact(32) {
            if e[2] != 0 && e[5..21] == want {
                let blocks = chain(e[3], e[4]);
                let mut data = Vec::new();
                for d in blocks {
                    // The last block: no next track, and the index of its last byte.
                    data.extend_from_slice(if d[0] != 0 { &d[2..] } else { &d[2..(d[1] as usize + 1).max(2)] });
                }
                return Some((e[2], data));
            }
        }
    }
    None
}

/// PETSCII name (upper case ASCII is the same), padded with shifted spaces.
fn pad(dst: &mut [u8], name: &str) {
    for (i, d) in dst.iter_mut().enumerate() {
        *d = name.as_bytes().get(i).copied().map(|c| c.to_ascii_uppercase()).unwrap_or(0xA0);
    }
}

/// A generic 8K cartridge (.crt, type 0, EXROM low / GAME high) whose code
/// runs at power-on (CBM80 signature) and exits VICE with `status`.
pub fn crt_exit(name: &str, status: u8) -> Vec<u8> {
    let mut rom = vec![0xFFu8; 0x2000];
    // $8000: cold start, warm start vectors -> $8009; $8004: "CBM80".
    rom[0..4].copy_from_slice(&[0x09, 0x80, 0x09, 0x80]);
    rom[4..9].copy_from_slice(&[0xC3, 0xC2, 0xCD, 0x38, 0x30]);
    // $8009: SEI, then the exit sequence.
    rom[9] = 0x78;
    let code = exit_with(0x800A, status);
    rom[10..10 + code.len()].copy_from_slice(&code);
    let mut v = Vec::new();
    v.extend_from_slice(b"C64 CARTRIDGE   ");
    v.extend_from_slice(&0x40u32.to_be_bytes()); // header length
    v.extend_from_slice(&0x0100u16.to_be_bytes()); // version 1.0
    v.extend_from_slice(&0u16.to_be_bytes()); // hardware type 0: normal cartridge
    v.push(0); // EXROM line: active (low)
    v.push(1); // GAME line: inactive (high) -> 8K at $8000
    v.extend_from_slice(&[0; 6]);
    let mut n = [0u8; 32];
    n[..name.len().min(32)].copy_from_slice(&name.as_bytes()[..name.len().min(32)]);
    v.extend_from_slice(&n);
    assert_eq!(v.len(), 0x40);
    v.extend_from_slice(b"CHIP");
    v.extend_from_slice(&(0x10u32 + 0x2000).to_be_bytes());
    v.extend_from_slice(&0u16.to_be_bytes()); // ROM
    v.extend_from_slice(&0u16.to_be_bytes()); // bank 0
    v.extend_from_slice(&0x8000u16.to_be_bytes());
    v.extend_from_slice(&0x2000u16.to_be_bytes());
    v.extend_from_slice(&rom);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn d64_files_are_found_and_the_disk_can_be_filled() {
        let prg: Vec<u8> = (0..600u16).map(|i| i as u8).collect();
        let mut img = d64("DISK", "TEST", &prg);
        assert_eq!(d64_file(&img, b"TEST"), Some((0x82, prg)));
        assert_eq!(d64_file(&img, b"TES"), None);
        assert_eq!(d64_file(&img, b"A NAME THAT IS TOO LONG"), None);
        let free = |img: &[u8]| (1..=35).filter(|t| *t != 18).map(|t| img[offset(18, 0) + 4 * t] as usize).sum::<usize>();
        let bits = |img: &[u8]| (1..=35).filter(|t| *t != 18).map(|t| img[offset(18, 0) + 4 * t + 1..][..3].iter().map(|b| b.count_ones() as usize).sum::<usize>()).sum::<usize>();
        assert_eq!(free(&img), 664 - 3);
        d64_fill(&mut img, 5);
        assert_eq!((free(&img), bits(&img)), (5, 5));
    }

    #[test]
    fn d64_has_the_right_size_bam_and_directory() {
        let prg = exit_prg(42);
        let img = d64("VICEBOOT", "TEST", &prg);
        assert_eq!(img.len(), 174_848);
        let b = offset(18, 0);
        assert_eq!(&img[b..b + 3], &[18, 1, 0x41]);
        // Track 17: one sector used by the file; track 18: BAM + directory.
        assert_eq!(img[b + 4 * 17], 20);
        assert_eq!(img[b + 4 * 18], 17);
        let d = offset(18, 1);
        assert_eq!(&img[d + 2..d + 9], &[0x82, 17, 0, b'T', b'E', b'S', b'T']);
        let f = offset(17, 0);
        assert_eq!(img[f], 0);
        assert_eq!(img[f + 1] as usize, prg.len() + 1);
        assert_eq!(&img[f + 2..f + 2 + prg.len()], &prg[..]);
    }

    /// The mouse program's branches land where the listing says.
    #[test]
    fn mouse_program_branches() {
        let p = mouse_prg();
        let code = &p[2 + 12..]; // after the load address and the BASIC stub
        let target = |at: usize| (at as isize + 2 + code[at + 1] as i8 as isize) as usize;
        let find = |pat: &[u8]| code.windows(pat.len()).position(|w| w == pat).unwrap();
        let w1 = find(&[0x88, 0xD0]);
        assert_eq!(target(w1 + 1), w1); // BNE w1 -> DEY
        let lp = find(&[0xAD, 0x01, 0xDC]);
        assert_eq!(target(lp + 5), lp); // BNE loop
        assert_eq!(target(lp + 12), lp); // BEQ loop
        assert_eq!(&code[lp + 14..lp + 19], &[0xA9, 51, 0x8D, 0xFF, 0xD7]);
        let jmp = 0x080D + lp + 19;
        assert_eq!(&code[lp + 19..], &[0x4C, jmp as u8, (jmp >> 8) as u8]);
    }

    #[test]
    fn programs_encode_as_listed() {
        assert_eq!(exit_with(0x080D, 42), vec![0xA9, 42, 0x8D, 0xFF, 0xD7, 0x4C, 0x12, 0x08]);
        let p = tone_prg(440.0);
        // 440 Hz at 985248 Hz: 7493 = $1D45.
        assert_eq!(&p[2 + 12 + 5..2 + 12 + 7], &[0xA9, 0x45]);
        let crt = crt_exit("T", 43);
        assert_eq!(crt.len(), 0x40 + 0x10 + 0x2000);
        assert_eq!(&crt[0x50 + 4..0x50 + 9], b"\xC3\xC2\xCD80");
    }
}

/// C64 BASIC V2 keywords, in token order ($80..$CB), then `GO` ($CB).
const BASIC_KEYWORDS: [&str; 76] = [
    "END", "FOR", "NEXT", "DATA", "INPUT#", "INPUT", "DIM", "READ", "LET", "GOTO", "RUN", "IF", "RESTORE", "GOSUB", "RETURN", "REM", "STOP", "ON",
    "WAIT", "LOAD", "SAVE", "VERIFY", "DEF", "POKE", "PRINT#", "PRINT", "CONT", "LIST", "CLR", "CMD", "SYS", "OPEN", "CLOSE", "GET", "NEW", "TAB(",
    "TO", "FN", "SPC(", "THEN", "NOT", "STEP", "+", "-", "*", "/", "^", "AND", "OR", ">", "=", "<", "SGN", "INT", "ABS", "USR", "FRE", "POS", "SQR",
    "RND", "LOG", "EXP", "COS", "SIN", "TAN", "ATN", "PEEK", "LEN", "STR$", "VAL", "ASC", "CHR$", "LEFT$", "RIGHT$", "MID$", "GO",
];

/// Tokenizes one BASIC line like the C64's editor: keywords outside strings
/// (and outside REM/DATA text) become tokens, the first match in token order
/// wins at each position (as in the ROM's crunch routine).
fn crunch(text: &str) -> Vec<u8> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let (mut i, mut quoted, mut literal) = (0, false, false);
    while i < b.len() {
        let c = b[i];
        if c == b'"' {
            quoted = !quoted;
        }
        if !quoted && !literal {
            if let Some((t, k)) = BASIC_KEYWORDS.iter().enumerate().find(|(_, k)| b[i..].starts_with(k.as_bytes())) {
                out.push(0x80 + t as u8);
                i += k.len();
                // REM and DATA: the rest is text.
                literal = *k == "REM" || *k == "DATA";
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

/// A BASIC program at $0801 (load address + lines).
pub fn basic_prg(lines: &[(u16, &str)]) -> Vec<u8> {
    let mut v = vec![0x01, 0x08];
    let mut addr: u16 = 0x0801;
    for &(n, text) in lines {
        let body = crunch(text);
        let next = addr + 2 + 2 + body.len() as u16 + 1;
        v.extend_from_slice(&next.to_le_bytes());
        v.extend_from_slice(&n.to_le_bytes());
        v.extend_from_slice(&body);
        v.push(0);
        addr = next;
    }
    v.extend_from_slice(&[0, 0]);
    v
}

/// Prints "HELLO PRINTER" on device 4, then exits VICE with 42.
pub fn printer_prg() -> Vec<u8> {
    basic_prg(&[(10, "OPEN4,4:PRINT#4,\"HELLO PRINTER\":CLOSE4"), (20, "POKE55295,42")])
}

/// Text the RS232 program sends, and the reply it waits for.
pub const RS232_TEXT: &str = "HELLO RS232";
pub const RS232_REPLY: u8 = b'P';

/// Opens the user port RS232 at 1200 baud 8N1, sends "HELLO RS232" + CR,
/// waits for a 'P' from the other side: exit 42, or 1 after about 20 s.
pub fn rs232_prg() -> Vec<u8> {
    basic_prg(&[
        (10, "OPEN2,2,0,CHR$(8):PRINT#2,\"HELLO RS232\""),
        (20, "FORI=1TO3000:GET#2,A$:IFA$=\"P\"THEN50"),
        (30, "NEXT"),
        (40, "CLOSE2:POKE55295,1"),
        (50, "CLOSE2:POKE55295,42"),
    ])
}

#[cfg(test)]
mod basic_tests {
    use super::*;

    #[test]
    fn crunches_like_the_rom() {
        // 10 PRINT "HI":GOTO10  ->  99 22 48 49 22 3A 89 31 30
        assert_eq!(crunch("PRINT\"HI\":GOTO10"), [0x99, 0x22, b'H', b'I', 0x22, b':', 0x89, b'1', b'0']);
        assert_eq!(crunch("PRINT#4,\"TO\""), [0x98, b'4', b',', 0x22, b'T', b'O', 0x22]);
        assert_eq!(crunch("FORI=1TO3"), [0x81, b'I', 0xB2, b'1', 0xA4, b'3']);
        assert_eq!(crunch("A$=CHR$(8)"), [b'A', b'$', 0xB2, 0xC7, b'(', b'8', b')']);
        assert_eq!(crunch("REM PRINT"), [0x8F, b' ', b'P', b'R', b'I', b'N', b'T']);
    }

    #[test]
    fn line_links() {
        let p = basic_prg(&[(10, "END")]);
        // 01 08 | 07 08 0A 00 80 00 | 00 00
        assert_eq!(p, [0x01, 0x08, 0x07, 0x08, 0x0A, 0x00, 0x80, 0x00, 0x00, 0x00]);
    }
}

//! Small C64 programs and media for the Phase 9 end-to-end tests (ADR 0018):
//! a PRG with a BASIC stub, a D64 disk image holding it, an 8K CRT cartridge,
//! and a SID tone program. Hand-assembled 6502 code, with the listings next
//! to the bytes. They write to VICE's debug cartridge register ($D7FF) so the
//! emulator exits with a known status: proof that the code ran.

pub use cargo_c64::d64;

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

/// A D64 image named `disk` with one PRG file `name` holding `prg` (load address included),
/// written by the users' own tool. Names in capitals, as the C64 shows them at power-on.
pub fn d64(disk: &str, name: &str, prg: &[u8]) -> Vec<u8> {
    let mut d = d64::Disk::new(&disk.to_lowercase(), "vb").expect("disk name");
    d.add(&name.to_lowercase(), d64::Kind::Prg, prg).expect("fits on the disk");
    d.image()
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

/// Real drives through a USB adapter (Phase 11.1, ADR 0031): unit 8 is the real drive, behind it the simulated drive
/// of `iecbridge::sim::testdisk` (the kernel test puts it there). Through the KERNAL as any program would: the
/// status after power-on, the directory, a LOAD to $C000 (SETNAM, SETLFS, LOAD) and the sum of its bytes, a SEQ file
/// written and read back, a scratch and a missing file. Exit 42, or 10 to 18 for the step that went wrong.
///
/// `wait`: first a second by the C64's clock (`TI`), so a choice in VICE's menu comes before the first drive command.
pub fn iec_prg(wait: bool) -> Vec<u8> {
    let program = iecbridge::sim::testdisk::program();
    // LOAD with secondary address 0: to $C000, without the two bytes of the load address.
    let data = &program[2..];
    let end = 0xC000 + data.len();
    let sum: u32 = data.iter().map(|&b| b as u32).sum();
    let lines = [
        "OPEN15,8,15:INPUT#15,E,E$,T,S:IFE<>73THENPOKE55295,10".to_string(),
        "N=0:OPEN2,8,0,\"$\"".into(),
        "GET#2,A$:N=N+1:IFST=0THEN30".into(),
        format!("CLOSE2:IFN<>{}THENPOKE55295,11", DIRECTORY_BYTES),
        "FORI=1TO4:POKE49407+I,ASC(MID$(\"TEST\",I,1)):NEXT".into(),
        "POKE780,4:POKE781,0:POKE782,193:POKE783,0:SYS65469".into(),
        "POKE780,1:POKE781,8:POKE782,0:SYS65466".into(),
        "POKE780,0:POKE781,0:POKE782,192:SYS65493".into(),
        "IFPEEK(783)AND1THENPOKE55295,12".into(),
        format!("IFPEEK(781)+256*PEEK(782)<>{end}THENPOKE55295,13"),
        format!("S=0:FORI=49152TO{}:S=S+PEEK(I):NEXT:IFS<>{sum}THENPOKE55295,14", end - 1),
        "OPEN3,8,3,\"NEW,S,W\":PRINT#3,\"HELLO\";:CLOSE3".into(),
        "INPUT#15,E,E$,T,S:IFE<>0THENPOKE55295,15".into(),
        "OPEN3,8,3,\"NEW,S,R\":B$=\"\"".into(),
        "GET#3,A$:B$=B$+A$:IFST=0THEN150".into(),
        "CLOSE3:IFB$<>\"HELLO\"THENPOKE55295,16".into(),
        "PRINT#15,\"S0:NEW\":INPUT#15,E,E$,T,S:IFE<>1ORT<>1THENPOKE55295,17".into(),
        "OPEN3,8,3,\"NOPE\":INPUT#15,E,E$,T,S:CLOSE3:IFE<>62THENPOKE55295,18".into(),
        "CLOSE15:POKE55295,42".into(),
    ];
    let numbered: Vec<(u16, &str)> = lines.iter().enumerate().map(|(i, l)| (10 * (i as u16 + 1), l.as_str())).collect();
    let mut all = Vec::new();
    if wait {
        all.extend_from_slice(&[(1, "T=TI+60"), (2, "IFTI<TTHEN2")]);
    }
    all.extend(numbered);
    basic_prg(&all)
}

/// The length of the simulated drive's directory as `LOAD"$",8` gets it (`testdisk::transcript`: "directory: 111 bytes").
pub const DIRECTORY_BYTES: u32 = 111;

/// Unit 8 is set to the real drive, and there is no adapter: VICE falls back to its file system device, and the C64
/// reads its status, "73" after the start. Exit 43, or 20 for another status.
pub fn iec_none_prg() -> Vec<u8> {
    basic_prg(&[(10, "OPEN15,8,15:INPUT#15,E:CLOSE15:IFE<>73THENPOKE55295,20"), (20, "POKE55295,43")])
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn the_drive_programs_number_their_lines_as_their_jumps_expect() {
        // `THEN30` and `THEN150` jump back to the GET# lines: the 3rd and the 15th.
        let p = iec_prg(false);
        let lines = listed(&p);
        assert!(lines[2].0 == 30 && lines[2].1.starts_with(&[0xA1, b'#']), "{:?}", lines[2]);
        assert!(lines[14].0 == 150 && lines[14].1.starts_with(&[0xA1, b'#']), "{:?}", lines[14]);
        assert_eq!(lines.len(), 19);
        // The waiting one: two lines in front, the rest the same.
        let waiting = listed(&iec_prg(true));
        assert_eq!((waiting[0].0, waiting[1].0), (1, 2));
        assert_eq!(&waiting[2..], &lines[..]);
        assert_eq!(listed(&iec_none_prg()).len(), 2);
    }

    /// The lines of a BASIC program: number and tokenized text.
    fn listed(p: &[u8]) -> Vec<(u16, Vec<u8>)> {
        let mut v = Vec::new();
        let mut i = 2;
        while p[i] != 0 || p[i + 1] != 0 {
            let n = u16::from_le_bytes([p[i + 2], p[i + 3]]);
            let end = i + 4 + p[i + 4..].iter().position(|&b| b == 0).unwrap();
            v.push((n, p[i + 4..end].to_vec()));
            i = end + 1;
        }
        v
    }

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

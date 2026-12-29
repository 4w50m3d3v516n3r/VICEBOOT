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

/// The real disk behind VICE's emulated drive (Phase 11.1f, ADR 0084): the disk of the simulated drive, which the
/// kernel test puts behind `/real/drive8.d64`. `START` (first, for autostart) exits VICE with 44, `DATA` is the program
/// of `iec_prg`, `OLD` and `GONE` are SEQ files.
pub fn real_d64() -> Vec<u8> {
    let mut d = d64::Disk::new("real disk", "rd").expect("disk name");
    d.add("start", d64::Kind::Prg, &exit_prg(44)).expect("fits");
    d.add("data", d64::Kind::Prg, &iecbridge::sim::testdisk::program()).expect("fits");
    d.add("old", d64::Kind::Seq, b"HELLO").expect("fits");
    d.add("gone", d64::Kind::Seq, b"BYE").expect("fits");
    d.image()
}

/// Drive code for `real_prg`, at $0500 of the 1541: reads track 18, sector 0 into buffer 0 ($0300) through the job
/// queue, as fast loaders do (job 0: track $06, sector $07, code $00), and sums its 256 bytes.
/// ```text
/// 0500 A9 12     LDA #18
/// 0502 85 06     STA $06      track of job 0
/// 0504 A9 00     LDA #0
/// 0506 85 07     STA $07      sector
/// 0508 A9 80     LDA #$80
/// 050A 85 00     STA $00      job 0: read
/// 050C A5 00     LDA $00      wait while bit 7 is set
/// 050E 30 FC     BMI $050C
/// 0510 8D 82 05  STA $0582    the result: 1 is OK
/// 0513 A9 00     LDA #0
/// 0515 8D 80 05  STA $0580    sum, low
/// 0518 8D 81 05  STA $0581    sum, high
/// 051B AA        TAX
/// 051C 18        CLC
/// 051D BD 00 03  LDA $0300,X
/// 0520 6D 80 05  ADC $0580
/// 0523 8D 80 05  STA $0580
/// 0526 90 03     BCC $052B
/// 0528 EE 81 05  INC $0581
/// 052B E8        INX
/// 052C D0 EE     BNE $051C
/// 052E 60        RTS
/// ```
pub const REAL_DRIVE_CODE: [u8; 47] = [
    0xA9, 0x12, 0x85, 0x06, 0xA9, 0x00, 0x85, 0x07, 0xA9, 0x80, 0x85, 0x00, 0xA5, 0x00, 0x30, 0xFC, 0x8D, 0x82, 0x05, 0xA9, 0x00, 0x8D, 0x80, 0x05,
    0x8D, 0x81, 0x05, 0xAA, 0x18, 0xBD, 0x00, 0x03, 0x6D, 0x80, 0x05, 0x8D, 0x80, 0x05, 0x90, 0x03, 0xEE, 0x81, 0x05, 0xE8, 0xD0, 0xEE, 0x60,
];

/// The C64 side of the real-disk test: VICE's emulated 1541 (true drive emulation) works on `/real/drive8.d64`, whose
/// blocks come from the simulated drive's disk `real_d64`. The drive code runs before anything is written: the BAM
/// in block 18/0 changes with each file. Exit 42, or 50 to 57 for the step that went wrong:
/// - 50: `I0` (initialize) gave an error; 51/52: LOAD of `DATA` failed, or its bytes have another sum;
/// - 53: rename `OLD` to `NEW` failed; 54: scratch of `GONE` didn't report 1 file; 55: writing `NOTE` failed;
/// - 56: the drive code's job didn't end with 1 (OK); 57: its sum of block 18/0 is another than the disk's.
pub fn real_prg() -> Vec<u8> {
    let disk = real_d64();
    let bam = &disk[d64::offset(18, 0)..][..256];
    let bam_sum = bam.iter().map(|&b| b as u32).sum::<u32>() & 0xffff;
    let program = iecbridge::sim::testdisk::program();
    let data = &program[2..];
    let end = 0xC000 + data.len();
    let sum: u32 = data.iter().map(|&b| b as u32).sum();
    let chr = |bytes: &[u8]| bytes.iter().map(|b| format!("CHR$({b})")).collect::<String>();
    let (first, second) = REAL_DRIVE_CODE.split_at(30);
    let lines = [
        "OPEN15,8,15,\"I0\":INPUT#15,E,E$,T,S:IFE<>0THENPOKE55295,50".to_string(),
        "FORI=1TO4:POKE49407+I,ASC(MID$(\"DATA\",I,1)):NEXT".into(),
        "POKE780,4:POKE781,0:POKE782,193:POKE783,0:SYS65469".into(),
        "POKE780,1:POKE781,8:POKE782,0:SYS65466".into(),
        "POKE780,0:POKE781,0:POKE782,192:SYS65493".into(),
        format!("IFPEEK(783)AND1ORPEEK(781)+256*PEEK(782)<>{end}THENPOKE55295,51"),
        format!("S=0:FORI=49152TO{}:S=S+PEEK(I):NEXT:IFS<>{sum}THENPOKE55295,52", end - 1),
        format!("PRINT#15,\"M-W\"CHR$(0)CHR$(5)CHR$({}){}", first.len(), chr(first)),
        format!("PRINT#15,\"M-W\"CHR$({})CHR$(5)CHR$({}){}", first.len(), second.len(), chr(second)),
        "PRINT#15,\"M-E\"CHR$(0)CHR$(5)".into(),
        "PRINT#15,\"M-R\"CHR$(128)CHR$(5)CHR$(3):GET#15,A$,B$,C$".into(),
        "IFASC(C$+CHR$(0))<>1THENPOKE55295,56".into(),
        format!("IFASC(A$+CHR$(0))+256*ASC(B$+CHR$(0))<>{bam_sum}THENPOKE55295,57"),
        "PRINT#15,\"R0:NEW=OLD\":INPUT#15,E,E$,T,S:IFE<>0THENPOKE55295,53".into(),
        "PRINT#15,\"S0:GONE\":INPUT#15,E,E$,T,S:IFE<>1ORT<>1THENPOKE55295,54".into(),
        "OPEN3,8,3,\"NOTE,S,W\":PRINT#3,\"WRITTEN\";:CLOSE3:INPUT#15,E,E$,T,S:IFE<>0THENPOKE55295,55".into(),
        "CLOSE15:POKE55295,42".into(),
    ];
    let numbered: Vec<(u16, &str)> = lines.iter().enumerate().map(|(i, l)| (10 * (i as u16 + 1), l.as_str())).collect();
    basic_prg(&numbered)
}

/// The real drive as the C64's own drive 8 (ADR 0086): what a user does with a fresh floppy. The disk is formatted
/// (the drive is busy for a minute and a half, and the C64 waits for it as it does at home), the program saves
/// itself, verifies what the drive wrote (a `?VERIFY ERROR` stops it: the test then runs into its time limit), renames
/// the file, reads its first two bytes back (the load address, $0801) and initialises the drive. Every step asks the
/// drive for its message. Exit 42, or 10 to 15 for the step that went wrong.
pub fn iec_direct_prg() -> Vec<u8> {
    basic_prg(&[
        (10, "OPEN15,8,15,\"N0:FRESH,AB\":INPUT#15,E,E$,T,S:IFE<>0THENPOKE55295,10"),
        (20, "SAVE\"PROG\",8:INPUT#15,E,E$,T,S:IFE<>0THENPOKE55295,11"),
        (30, "VERIFY\"PROG\",8"),
        (40, "PRINT#15,\"R0:GAME=PROG\":INPUT#15,E,E$,T,S:IFE<>0THENPOKE55295,13"),
        (50, "OPEN2,8,2,\"GAME,P,R\":GET#2,A$,B$:CLOSE2:IFASC(A$+CHR$(0))<>1ORASC(B$+CHR$(0))<>8THENPOKE55295,14"),
        (60, "PRINT#15,\"I0\":INPUT#15,E,E$,T,S:IFE<>0THENPOKE55295,15"),
        (70, "CLOSE15:POKE55295,42"),
    ])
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
        // SAVE ($94) and VERIFY ($95) are tokens, not letters the C64 would take for variables.
        let direct = listed(&iec_direct_prg());
        assert_eq!(direct.len(), 7);
        assert!(direct[1].1.starts_with(&[0x94, b'"']) && direct[2].1.starts_with(&[0x95, b'"']), "{:?}", &direct[1..3]);
    }

    #[test]
    fn the_real_disk_program() {
        let lines = listed(&real_prg());
        assert_eq!(lines.len(), 17);
        // A tokenized BASIC line may have up to 255 bytes; the M-W lines are the longest.
        assert!(lines.iter().all(|(_, l)| l.len() < 250), "{:?}", lines.iter().map(|(_, l)| l.len()).max());
        // The drive code's branches land where its listing says.
        let c = &REAL_DRIVE_CODE;
        let target = |at: usize| (0x0500 + at as isize + 2 + c[at + 1] as i8 as isize) as usize;
        assert_eq!(target(0x0E), 0x050C);
        assert_eq!(target(0x26), 0x052B);
        assert_eq!(target(0x2C), 0x051C);
        let disk = real_d64();
        assert_eq!(d64::read(&disk, b"OLD").map(|(k, d)| (k, d)), Some((0x81, b"HELLO".to_vec())));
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

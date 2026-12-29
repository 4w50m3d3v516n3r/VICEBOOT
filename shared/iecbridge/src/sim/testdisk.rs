//! The disk and the transcript shared by the kernel test `tests/iec.rs` and
//! the program `userland/iectests/iec.c`, and checked here on the host by
//! doing what that program does.

use super::Bus;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// "TEST" on the disk: a PRG of 1002 bytes.
pub fn program() -> Vec<u8> {
    let mut p = alloc::vec![0x01, 0x08];
    p.extend((0..1000u32).map(|i| (i * 7) as u8));
    p
}

/// A bus with drive 8 and the disk the program expects.
pub fn bus() -> Bus {
    let mut bus = Bus::with_drive();
    bus.drive(8).add(b"TEST", b'P', &program());
    bus.drive(8).add(b"NOTES", b'S', b"HELLO");
    bus
}

/// The program's `sum`.
pub fn sum(data: &[u8]) -> u32 {
    data.iter().fold(0u32, |s, &b| s.wrapping_mul(31).wrapping_add(b as u32))
}

/// What `userland/iectests/iec.c` must print, given the name the OpenCBM
/// functions report for the adapter.
pub fn transcript(adapter: &str) -> String {
    let s = sum(&program());
    format!(
        "adapter: {adapter}\n\
         status: 73,CBM DOS V2.6 1541,00,00\n\
         directory: 111 bytes\n\
         \"VICEBOOT        \" VB 2A\n   \
         \"TEST\"             PRG\n   \
         \"NOTES\"            SEQ\n\
         BLOCKS FREE.\n\
         TEST: 1002 bytes, starts 01 08 00 07, sum {s:08x}\n\
         T* in one read: 1002 bytes, eoi 1, sum {s:08x}\n\
         NOPE: -1\n\
         status: 62,FILE NOT FOUND,00,00\n\
         save NEW: 300 bytes taken\n\
         status: 00, OK,00,00\n\
         NEW: 300 bytes, as saved\n\
         save NEW again: 0 bytes taken\n\
         status: 63,FILE EXISTS,00,00\n\
         status: 01,FILES SCRATCHED,01,00\n\
         status: 31,SYNTAX ERROR,00,00\n\
         drive 9: listen 0, takes 0\n\
         reset: 0\n\
         status: 73,CBM DOS V2.6 1541,00,00\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Bridge;
    use crate::sim::{XuDevice, XumDevice};
    use crate::xu1541::Xu1541;
    use crate::xum1541::Xum1541;
    use core::fmt::Write;

    // `iec.c`, line by line, with the C functions' return values.

    fn load(b: &mut dyn Bridge, dev: u8, name: &[u8], max: usize) -> (i32, Vec<u8>) {
        let mut out = Vec::new();
        if b.open(dev, 0).is_err() {
            return (-2, out);
        }
        let _ = b.write(name);
        let _ = b.unlisten();
        let _ = b.talk(dev, 0);
        let mut found = true;
        while out.len() < max {
            let mut c = [0u8];
            if b.read(&mut c) != Ok(1) {
                found = false;
                break;
            }
            out.push(c[0]);
            if b.eoi() == Ok(true) {
                break;
            }
        }
        let _ = b.untalk();
        let _ = b.close(dev, 0);
        let _ = b.unlisten();
        (if found { out.len() as i32 } else { -1 }, out)
    }

    fn save(b: &mut dyn Bridge, dev: u8, name: &[u8], data: &[u8]) -> i32 {
        if b.open(dev, 1).is_err() {
            return -2;
        }
        let _ = b.write(name);
        let _ = b.unlisten();
        let _ = b.listen(dev, 1);
        let taken = data.iter().filter(|&&d| b.write(&[d]) == Ok(1)).count();
        let _ = b.unlisten();
        let _ = b.close(dev, 1);
        let _ = b.unlisten();
        taken as i32
    }

    fn command(b: &mut dyn Bridge, dev: u8, text: &[u8]) {
        let _ = b.listen(dev, 15);
        let _ = b.write(text);
        let _ = b.unlisten();
    }

    fn status(b: &mut dyn Bridge, dev: u8, o: &mut String) {
        o.push_str("status: ");
        if b.talk(dev, 15).is_err() {
            o.push_str("no answer\n");
            return;
        }
        let mut c = [0u8];
        while b.read(&mut c) == Ok(1) {
            if c[0] != b'\r' {
                o.push(c[0] as char);
            }
            if b.eoi() == Ok(true) {
                break;
            }
        }
        let _ = b.untalk();
        o.push('\n');
    }

    fn the_program(b: &mut dyn Bridge, adapter: &str) -> String {
        let mut o = String::new();
        writeln!(o, "adapter: {adapter}").unwrap();
        status(b, 8, &mut o);
        let (n, buf) = load(b, 8, b"$", 8192);
        writeln!(o, "directory: {n} bytes").unwrap();
        let mut i = 6;
        while i < n as usize {
            if buf[i] == 0 {
                o.push('\n');
                i += 4;
            } else if (0x20..0x60).contains(&buf[i]) {
                o.push(buf[i] as char);
            }
            i += 1;
        }
        let (n, buf) = load(b, 8, b"TEST", 8192);
        writeln!(o, "TEST: {n} bytes, starts {:02x} {:02x} {:02x} {:02x}, sum {:08x}", buf[0], buf[1], buf[2], buf[3], sum(&buf)).unwrap();
        // cbm_open with a name: open, write, unlisten
        let _ = b.open(8, 0);
        let _ = b.write(b"T*");
        let _ = b.unlisten();
        let _ = b.talk(8, 0);
        let mut big = alloc::vec![0u8; 4096];
        let n = b.read(&mut big).unwrap();
        writeln!(o, "T* in one read: {n} bytes, eoi {}, sum {:08x}", b.eoi().unwrap() as u8, sum(&big[..n])).unwrap();
        let _ = b.untalk();
        let _ = b.close(8, 0);
        let _ = b.unlisten();
        writeln!(o, "NOPE: {}", load(b, 8, b"NOPE", 8192).0).unwrap();
        status(b, 8, &mut o);
        let data: Vec<u8> = (0..300u32).map(|i| (i ^ 0x5a) as u8).collect();
        writeln!(o, "save NEW: {} bytes taken", save(b, 8, b"NEW", &data)).unwrap();
        status(b, 8, &mut o);
        let (n, buf) = load(b, 8, b"NEW", 8192);
        writeln!(o, "NEW: {n} bytes, {}", if buf == data { "as saved" } else { "DIFFERENT" }).unwrap();
        writeln!(o, "save NEW again: {} bytes taken", save(b, 8, b"NEW", &data[..3])).unwrap();
        status(b, 8, &mut o);
        command(b, 8, b"S0:NEW");
        status(b, 8, &mut o);
        command(b, 8, b"BOGUS");
        status(b, 8, &mut o);
        // Drive 8 acknowledges the ATN bytes for drive 9 too; only data shows that nobody is there.
        // (A TALK would wait for drive 9 forever.)
        let listen = b.listen(9, 15).is_err() as u8;
        let takes = b.write(b"I").unwrap_or(99);
        let _ = b.unlisten();
        writeln!(o, "drive 9: listen {listen}, takes {takes}").unwrap();
        writeln!(o, "reset: {}", b.reset().is_err() as u8).unwrap();
        status(b, 8, &mut o);
        o
    }

    #[test]
    fn the_transcript_is_what_the_calls_give_with_both_adapters() {
        let mut xum = Xum1541::open(XumDevice::new(bus())).ok().unwrap();
        assert_eq!(the_program(&mut xum, "A"), transcript("A"));
        let mut device = XuDevice::new(bus());
        device.busy_polls = 3;
        let mut xu = Xu1541::open(device).ok().unwrap();
        assert_eq!(the_program(&mut xu, "B"), transcript("B"));
    }
}

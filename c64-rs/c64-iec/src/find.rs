//! Which drives there are.

use core::fmt;

use c64_kernal::disk::{self, Error, message_of, send_bytes};

use crate::memory::read_from;

/// What a drive is, from [`kind`]. Print it with `{}` for its name, such as "1541".
///
/// It matters for what a drive can do beyond files: [`run`](crate::run) needs a drive with a processor of its own,
/// `c64::loader` one with the 1541's (a 1541, 1570 or 1571).
///
/// ```ignore
/// use c64::drive::Kind;
/// match drive::kind(8)? {
///     Kind::C1581 => println!("Room for 790 KB"),
///     Kind::C1571 => println!("It can use both sides of a disk"),
///     Kind::C1540 | Kind::C1541 | Kind::C1570 => println!("One side, 166 KB"),
///     Kind::Sd2Iec => println!("No disk at all: a memory card"),
///     Kind::Other => println!("Something else"),
/// }
/// # Ok::<(), disk::Error>(())
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The 1540, made for the VIC-20. It is too fast for a C64 and hangs with everything, also with
    /// [`kind`], unless the screen is off: `vic::CONTROL1.write(vic::Control1::empty())`.
    C1540,
    /// The 1541, also the 1541-II: the C64's usual drive. The drives of a 1541 Ultimate and of most emulators say
    /// this, too, because they do everything as a 1541 does.
    C1541,
    /// The 1570: a 1571 with one head.
    C1570,
    /// The 1571, for both sides of a disk.
    C1571,
    /// The 1581, for small disks of 3 1/2 inches.
    C1581,
    /// An SD2IEC or uIEC: files on a memory card. It has no processor for your programs ([`run`](crate::run)).
    Sd2Iec,
    /// It answers, but with a ROM that [`kind`] doesn't know, JiffyDOS for example.
    Other,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Kind::C1540 => "1540",
            Kind::C1541 => "1541",
            Kind::C1570 => "1570",
            Kind::C1571 => "1571",
            Kind::C1581 => "1581",
            Kind::Sd2Iec => "SD2IEC",
            Kind::Other => "another drive",
        })
    }
}

/// The same text, without the 4 KB of a derived one.
impl fmt::Debug for Kind {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// The numbers of the drives that are there and switched on, from 8 to 11, smallest first.
///
/// It asks each number with [`disk::is_there`](c64_kernal::disk::is_there), when the loop gets to it. That also reads
/// each drive's message, so a message that was waiting is gone afterwards.
///
/// ```ignore
/// for n in drive::all() {
///     println!("Drive {n}: {}", drive::kind(n)?);
/// }
/// # Ok::<(), disk::Error>(())
/// ```
pub fn all() -> impl Iterator<Item = u8> {
    (8..=11).filter(|&n| disk::is_there(n))
}

/// What the drive with this number is.
///
/// It takes a quarter of a second and disturbs nothing: files stay open. (Many programs send `UI` to find out. That
/// resets a 1541.)
///
/// How: first the command `X?`, which only an SD2IEC answers with its name (the others say "syntax error"). Then it
/// reads four bytes of the drive's ROM with `M-R`, where Commodore's drives have their name: at `$E5C4` ("1541",
/// "1570", "1571", or "V170" in a 1540) and at `$A6E7` ("1581"). [`Kind::Other`] if neither fits.
///
/// [`Error::NoDrive`](c64_kernal::disk::Error::NoDrive) if there is no drive with this number.
///
/// ```ignore
/// if drive::kind(9)? == drive::Kind::C1541 {
///     println!("A 1541 is number 9");
/// }
/// # Ok::<(), disk::Error>(())
/// ```
pub fn kind(device: u8) -> Result<Kind, Error> {
    // An SD2IEC first: it has values ready for programs that look into the ROM, and would pass for a 1541. It tells its
    // version if one asks; the others say only "syntax error", and forget it.
    let mut buffer = [0; 40];
    message_of(device, &mut buffer)?;
    send_bytes(device, b"X?");
    let answer = message_of(device, &mut buffer)?.as_bytes();
    if answer.windows(6).any(|w| w == b"SD2IEC") || answer.windows(4).any(|w| w == b"UIEC") {
        return Ok(Kind::Sd2Iec);
    }
    // The end of "CBM DOS V2.6 1541" in the ROM. The last letter has bit 7.
    for at in [0xE5C4, 0xA6E7] {
        let mut b = [0; 4];
        read_from(device, at, &mut b)?;
        let found = match &b.map(|c| c & 0x7F) {
            b"V170" => Kind::C1540,
            b"1541" => Kind::C1541,
            b"1570" => Kind::C1570,
            b"1571" => Kind::C1571,
            b"1581" => Kind::C1581,
            _ => continue,
        };
        return Ok(found);
    }
    Ok(Kind::Other)
}

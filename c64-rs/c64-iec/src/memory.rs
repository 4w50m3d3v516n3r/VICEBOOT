//! The memory of the computer in the drive.

use c64_kernal::disk::{Error, Until, answers, bytes_in, selected, send_bytes, status_of};

/// Reads from the drive's memory, RAM, ROM or chips, into `buffer`: as many bytes as it holds, from `address` on.
/// It uses the [selected](c64_kernal::disk::select) drive.
///
/// It sends the drive's command `M-R` for each piece of up to 32 bytes (the drive counts only within a page of 256
/// bytes, so a piece also ends there). [`Error::NoDrive`] if the drive isn't there, [`Error::ReadError`] if the
/// bytes don't come.
///
/// ```ignore
/// // Byte 3 of its zero page in a 1541: the job for buffer 3.
/// let mut job = [0];
/// drive::read_memory(0x0003, &mut job)?;
/// # Ok::<(), disk::Error>(())
/// ```
///
/// 256 bytes take almost a second.
///
/// The memory of a 1541: the RAM from `$0000` to `$07FF`, its chips (two VIA 6522) at `$1800` and `$1C00`, the ROM from
/// `$C000` on.
pub fn read_memory(address: u16, buffer: &mut [u8]) -> Result<(), Error> {
    read_from(selected(), address, buffer)
}

pub(crate) fn read_from(device: u8, mut address: u16, buffer: &mut [u8]) -> Result<(), Error> {
    let mut rest = buffer;
    while !rest.is_empty() {
        // The drive counts only within a page.
        let n = rest.len().min(32).min(0x100 - (address as usize & 0xFF));
        let (part, after) = rest.split_at_mut(n);
        read_part(device, address, part)?;
        address = address.wrapping_add(n as u16);
        rest = after;
    }
    Ok(())
}

#[inline(never)]
fn read_part(device: u8, address: u16, part: &mut [u8]) -> Result<(), Error> {
    let [low, high] = address.to_le_bytes();
    if !answers(device) {
        return Err(Error::NoDrive);
    }
    send_bytes(device, &[b'M', b'-', b'R', low, high, part.len() as u8]);
    // A 1541 sends a RETURN behind it, which would be its next message.
    let (n, status) = bytes_in(device, 0x6F, part, Until::End);
    let ok = status & 0x83 == 0 && n as usize == part.len();
    if ok { Ok(()) } else { Err(Error::ReadError) }
}

/// Writes into the drive's memory. For programs that [`run`] there, or to change how the drive works. 256 bytes take
/// almost a second. It uses the [selected](c64_kernal::disk::select) drive.
///
/// It sends the drive's command `M-W` for each piece of up to 32 bytes, and asks for the drive's message after each.
/// [`Error::NoDrive`] if the drive isn't there.
///
/// ```ignore
/// // For 1541s: look five times for a block that can't be read, and don't rattle.
/// drive::write_memory(0x006A, &[0x85])?;
/// # Ok::<(), disk::Error>(())
/// ```
///
/// The wrong byte in the wrong place, and the drive hangs until you switch it off and on. In a 1541, `$0500` to
/// `$05FF` is a good place for a program while no more than one file is open.
pub fn write_memory(address: u16, data: &[u8]) -> Result<(), Error> {
    let device = selected();
    let mut at = address;
    // A command has room for 35 bytes of data.
    for part in data.chunks(32) {
        let [low, high] = at.to_le_bytes();
        let mut command = [0u8; 38];
        for (to, from) in command.iter_mut().zip([b'M', b'-', b'W', low, high, part.len() as u8].iter().chain(part)) {
            *to = *from;
        }
        send_bytes(device, command.get(..6 + part.len()).unwrap_or(&[]));
        status_of(device)?;
        at = at.wrapping_add(part.len() as u16);
    }
    Ok(())
}

/// Lets the drive run the machine code at this address of its memory, with the command `M-E`. It has to end with
/// RTS, and the drive must be one with a 6502 (see [`kind`](crate::kind)); put it there with [`write_memory`] first.
///
/// The C64 waits until the program has ended, and then asks for the drive's message: a program can leave one.
/// [`Error::NoDrive`] if the drive isn't there.
///
/// ```ignore
/// // A short one for the 1541: the LED on. (LDA $1C00, ORA #8, STA $1C00, RTS)
/// drive::write_memory(0x0500, &[0xAD, 0x00, 0x1C, 0x09, 0x08, 0x8D, 0x00, 0x1C, 0x60])?;
/// drive::run(0x0500)?;
/// # Ok::<(), disk::Error>(())
/// ```
pub fn run(address: u16) -> Result<(), Error> {
    let [low, high] = address.to_le_bytes();
    let device = selected();
    send_bytes(device, &[b'M', b'-', b'E', low, high]);
    status_of(device).map(|_| ())
}

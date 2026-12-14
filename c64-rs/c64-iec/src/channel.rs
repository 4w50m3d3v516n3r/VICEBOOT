//! Bytes to and from a channel of the drive, and what it says about them.

use c64_kernal::disk::{Error, message_of};
use c64_kernal::{raw, with_kernal_here};

/// Sends up to 256 bytes. The caller asks for the drive's message.
#[inline(never)]
pub(crate) fn send(device: u8, channel: u8, data: &[u8]) {
    // In pieces over the stack: the data can lie under the KERNAL.
    let mut copy = [0u8; 64];
    let mut parts = data.chunks(64);
    let mut next = parts.next();
    with_kernal_here(|| {
        raw::listen(device);
        raw::second(0x60 | channel);
    });
    // The drive waits as long as we like between two bytes: it is the C64 that gives the clock.
    while let Some(part) = next {
        for (to, from) in copy.iter_mut().zip(part) {
            *to = *from;
        }
        let bytes = core::hint::black_box(&copy).get(..part.len()).unwrap_or(&[]);
        with_kernal_here(|| {
            for b in bytes {
                raw::ciout(*b);
            }
        });
        next = parts.next();
    }
    with_kernal_here(raw::unlsn);
}

/// Receives until the buffer is full or the drive marks its last byte. Gives the number of bytes.
#[inline(never)]
pub(crate) fn receive(device: u8, channel: u8, buffer: &mut [u8]) -> Result<usize, Error> {
    let r = with_kernal_here(|| {
        // The KERNAL only adds to its status: "that was the last byte" is still there from the message before.
        // SAFETY: the KERNAL's byte for READST.
        unsafe { (0x90 as *mut u8).write_volatile(0) };
        raw::talk(device);
        raw::tksa(0x60 | channel);
        let mut n = 0;
        for b in buffer.iter_mut() {
            // Writing goes into the RAM, whatever lies over it.
            *b = raw::acptr();
            let status = raw::readst();
            if status & 0x83 != 0 {
                n = usize::MAX;
                break;
            }
            n += 1;
            if status & 0x40 != 0 {
                break;
            }
        }
        raw::untlk();
        n
    });
    if r == usize::MAX { Err(Error::ReadError) } else { Ok(r) }
}

/// The numbers in the drive's message: the error's, track and sector.
#[inline(never)]
pub(crate) fn numbers(device: u8) -> Result<[u8; 3], Error> {
    let mut buffer = [0; 40];
    let mut parts = message_of(device, &mut buffer)?.split(',').map(|t| t.bytes().filter(u8::is_ascii_digit).fold(0u8, |n, c| n.wrapping_mul(10).wrapping_add(c - b'0')));
    let code = parts.next().unwrap_or(99);
    parts.next();
    Ok([code, parts.next().unwrap_or(0), parts.next().unwrap_or(0)])
}

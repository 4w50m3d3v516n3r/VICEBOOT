//! Bytes to and from a channel of the drive.

use c64_kernal::disk::{Error, Until, bytes_in, bytes_out};

/// Sends up to 256 bytes. The caller asks for the drive's message.
pub(crate) fn send(device: u8, channel: u8, data: &[u8]) {
    bytes_out(device, 0x60 | channel, data);
}

/// Receives until the buffer (1 to 256 bytes) is full or the drive marks its last byte. Gives the number of bytes.
pub(crate) fn receive(device: u8, channel: u8, buffer: &mut [u8]) -> Result<usize, Error> {
    let (n, status) = bytes_in(device, 0x60 | channel, buffer, Until::Full);
    if status & 0x83 != 0 {
        return Err(Error::ReadError);
    }
    Ok(if n == 0 { 256 } else { n as usize })
}

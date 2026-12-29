//! Blocks of a real 1541, about five times faster than with `U1`: code of our own in the drive
//! sends them with the `s2` transfer (ADR 0085).
//!
//! **Why it is fast, and why it is safe on an XU1541.** With the standard protocol a block costs a
//! command, a message and 256 bytes whose bits are timed in microseconds; the XU1541 does that
//! timing in software and loses its place when USB interrupts it ([`crate::xu1541`]). In the
//! `s2` transfer nothing is timed. A byte goes in four steps of two bits: the bit is on DATA, the
//! PC changes ATN ("taken", "next"), the drive answers by changing CLK. Either side may be as
//! slow as it likes; the other waits. So the adapter can be asked over USB while bytes move, and
//! no question has to be held back.
//!
//! **In the drive** run two programs from OpenCBM, unchanged ([`crate::drivecode`], sources in
//! `../drivecode/`): the transfer at `$0700` and a loop at `$0500` that takes a track and a
//! sector, reads the block with the ROM's own routine and sends a status byte and its 256
//! bytes. Track 0 ends the loop and the drive is its old self. They are sent with `M-W` and
//! started with `U4:`, read back before that: a wrong byte in the drive's memory would run.
//!
//! **What it costs:** the drive listens to nothing else meanwhile, its motor stays on, and no
//! second drive may be on the cable (ATN is the clock here, and every drive answers ATN). The
//! programs use ROM routines of the 1541 by their addresses, so the drive must be a 1541 of
//! some kind ([`MAGIC_1541`]).
//!
//! The steps on the bus are those of OpenCBM's d64copy (`libd64copy/s2.c`, `open_disk`,
//! `read_block`, `close_disk`).

use alloc::vec::Vec;

use crate::blocks::{self, command};
use crate::drivecode::{S2, S2_AT, TURBO_READ, TURBO_READ_AT};
use crate::{Bridge, Error, line};

/// What two bytes at `$FF40` are in the ROMs of the drives that are a 1541 inside, as OpenCBM
/// knows them (`lib/detect.c`, `cbm_identify`, the ones it calls `cbm_dt_cbm1541` and runs
/// these programs in): the 1540 and 1541, the 1541-II, the 1541C, and a 1541 with DolphinDOS,
/// SpeedDOS, ProfessionalDOS, JiffyDOS or 64'er DOS.
///
/// The first real drive this met was refused for it: only `$AA $AA` was known here then.
pub const MAGIC_1541: [[u8; 2]; 8] = [[0xaa, 0xaa], [0x0f, 0xf0], [0x18, 0xcd], [0xca, 0x10], [0x10, 0x6f], [0x10, 0x27], [0x85, 0x80], [0xea, 0xae]];

/// Why the fast way is not for this adapter and drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfit {
    /// The adapter cannot set single lines or has no `s2` transfer.
    Adapter,
    /// Not a 1541: these two bytes are at `$FF40` of its ROM.
    Drive([u8; 2]),
    /// A second drive answers, with this number.
    Second(u8),
}

/// How long the drive may take to answer a line, in milliseconds. It answers in microseconds;
/// this is for a drive that does not run our code after all.
pub const LINE_MS: u32 = 2000;

/// The pause after the loop was started, before the first block is asked for (d64copy's
/// 20 ms).
pub const SETTLE_MS: u32 = 20;

/// How long the drive may take for a block: its motor comes up to speed, the head moves, and a
/// block that reads badly is tried several times with the head moved about. After that the
/// drive is taken to be off or lost.
pub const JOB_MS: u32 = 15_000;

/// One turn of the disk, in milliseconds (300 turns a minute).
pub const TURN_MS: u32 = 200;

/// How many blocks ahead of where the head was thought to be the next one is asked for, at
/// first and at most. The drive needs time between a block's end and its status byte (it turns
/// the block's 325 bytes on the disk into 256), and how much is not known here: a block that
/// was missed took a whole turn longer, and that is seen and learnt from ([`Turbo::lead`]).
pub const LEAD: u32 = 1;
pub const LEAD_MAX: u32 = 8;

/// Sends `data` into the drive's memory and reads it back.
fn upload(b: &mut dyn Bridge, device: u8, address: u16, data: &[u8]) -> Result<(), Error> {
    blocks::write_memory(b, device, address, data)?;
    let mut back = Vec::new();
    for (i, piece) in data.chunks(128).enumerate() {
        back.extend(blocks::read_memory(b, device, address + i as u16 * 128, piece.len() as u8)?);
    }
    if back == data { Ok(()) } else { Err(Error::Protocol) }
}

/// Waits until the lines of `which` are pulled low (`low`) or let go.
fn wait(b: &mut dyn Bridge, which: u8, low: bool, ms: u32) -> Result<(), Error> {
    let start = b.now_ms();
    let mut asked = 0;
    loop {
        if (b.lines()? & which != 0) == low {
            return Ok(());
        }
        // By the clock, or (a bridge without one) by counting: a question takes a millisecond
        // or more.
        asked += 1;
        if b.now_ms().saturating_sub(start) >= ms as u64 || asked >= ms {
            return Err(Error::Timeout);
        }
        b.sleep_ms(1);
    }
}

/// A 1541 that runs the block loop. Between [`start`](Turbo::start) and [`stop`](Turbo::stop)
/// nothing else may be said on the bus.
#[derive(Debug)]
pub struct Turbo {
    pub device: u8,
    /// The block read last, and when its status byte came (the bridge's clock).
    last: Option<(u8, u8, u64)>,
    /// How many blocks ahead the next one is asked for: [`LEAD`], and one more each time a
    /// block took most of a turn although it should have been the next under the head.
    pub lead: u32,
    /// The block now asked for was chosen by [`Turbo::next`] after one of the same track.
    aimed: bool,
    /// Blocks that were aimed at and missed.
    pub missed: u32,
}

impl Turbo {
    /// Why [`start`](Self::start) would say `Unsupported`, for the log. None: it would go ahead.
    pub fn unfit(b: &mut dyn Bridge, device: u8) -> Result<Option<Unfit>, Error> {
        if !b.fast() {
            return Ok(Some(Unfit::Adapter));
        }
        let magic = blocks::read_memory(b, device, 0xff40, 2)?;
        if !MAGIC_1541.iter().any(|m| m[..] == magic[..]) {
            return Ok(Some(Unfit::Drive([magic[0], magic[1]])));
        }
        // ATN is the clock of the transfer, and every drive answers ATN.
        for other in (8..=11).filter(|&d| d != device) {
            if blocks::present(b, other)? {
                return Ok(Some(Unfit::Second(other)));
            }
        }
        Ok(None)
    }

    /// Loads the two programs into the drive and starts them. `Err(Unsupported)`: the adapter
    /// or the drive is not one this works with; nothing was changed. Any other error: the
    /// drive may be anywhere, reset the bus.
    pub fn start(b: &mut dyn Bridge, device: u8) -> Result<Turbo, Error> {
        if Self::unfit(b, device)?.is_some() {
            return Err(Error::Unsupported);
        }
        upload(b, device, S2_AT, &S2)?;
        upload(b, device, TURBO_READ_AT, &TURBO_READ)?;
        // `U4` jumps to $0503: the loop's start. It lets go of the bus, waits for CLK to be free,
        // pulls it, and waits for ATN (`init` at $070F).
        command(b, device, b"U4:")?;
        b.set_lines(0, line::CLOCK)?;
        wait(b, line::CLOCK, true, LINE_MS)?;
        b.set_lines(line::ATN, 0)?;
        b.sleep_ms(SETTLE_MS);
        Ok(Turbo { device, last: None, lead: LEAD, aimed: false, missed: 0 })
    }

    /// Reads a block. The result is the drive's job error: 0 for a good block; otherwise the
    /// error number minus 18 (2: `20,READ ERROR`, 3: `21`, 4: `22`, 5: `23` ...), and `buf` is
    /// whatever the drive's buffer held.
    ///
    /// **The adapter's firmware waits for the drive without a time limit** in its `s2`
    /// routines, and is dead when the drive never answers (switched off, say). So they are
    /// called only when the drive is seen to be ready on the bus: between blocks the loop holds
    /// CLK low, and it lets go of CLK when the first bit of the status byte is on DATA. Both are
    /// looked at over single lines, with a time limit of our own. `Err`: the drive is not in the
    /// loop any more; reset the bus.
    pub fn read(&mut self, b: &mut dyn Bridge, track: u8, sector: u8, buf: &mut [u8; 256]) -> Result<u8, Error> {
        assert!(track != 0, "track 0 ends the loop: Turbo::stop");
        let aimed = core::mem::take(&mut self.aimed) && self.last.is_some_and(|(t, _, _)| t == track);
        self.last = None;
        if b.lines()? & line::CLOCK == 0 {
            return Err(Error::Protocol);
        }
        let asked = b.now_ms();
        b.s2_write(&[track, sector])?;
        wait(b, line::CLOCK, false, JOB_MS)?;
        // The drive has read the block: the head is a little behind the block's end now.
        let now = b.now_ms();
        let mut status = [0u8];
        b.s2_read(&mut status)?;
        self.last = Some((track, sector, now));
        // Aimed at the next block under the head, and it took most of a turn: it had passed.
        if aimed && status[0] == 0 && now.saturating_sub(asked) > TURN_MS as u64 * 3 / 4 {
            self.missed += 1;
            self.lead = (self.lead + 1).min(LEAD_MAX);
        }
        b.s2_read(buf)?;
        Ok(status[0])
    }

    /// Was the block read last on `track`? Then [`next`](Turbo::next) knows where the head is.
    pub fn on_track(&self, track: u8) -> bool {
        self.last.is_some_and(|(t, _, _)| t == track)
    }

    /// Which block of `track` to read next: [`next_sector`] with what this loop read last.
    /// `wanted[s]`: block `s` is still to be read.
    pub fn next(&mut self, b: &dyn Bridge, track: u8, wanted: &[bool]) -> Option<u8> {
        let last = match self.last {
            Some((t, s, at)) if t == track => Some((s, b.now_ms().saturating_sub(at).min(u32::MAX as u64) as u32)),
            _ => None,
        };
        // With no clock there is nothing to aim with.
        self.aimed = last.is_some() && b.now_ms() != 0;
        next_sector(wanted, last, self.lead)
    }

    /// Ends the loop: track 0. The drive is at its commands again afterwards, and will read the
    /// disk's BAM anew before it next uses it (the loop sets its "disk changed" flag).
    pub fn stop(self, b: &mut dyn Bridge) -> Result<(), Error> {
        // As before a block: a drive that waits for us holds CLK. One that was switched off does
        // not, and the adapter would wait for it for ever.
        if b.lines()? & line::CLOCK == 0 {
            return Err(Error::Protocol);
        }
        b.s2_write(&[0])?;
        // The sector, which the drive still takes, bit by bit over single lines and without
        // waiting for the last confirmation: the drive lets go of CLK some 50 µs after it, and
        // the adapter's own `s2` routine would wait for a CLK it may have missed, for ever.
        b.set_lines(0, line::DATA)?;
        for pair in (1..=4).rev() {
            b.set_lines(0, line::ATN)?;
            wait(b, line::CLOCK, false, LINE_MS)?;
            b.set_lines(line::ATN, 0)?;
            if pair > 1 {
                wait(b, line::CLOCK, true, LINE_MS)?;
            }
        }
        b.sleep_ms(1);
        b.set_lines(0, line::DATA)?;
        b.set_lines(0, line::ATN)?;
        // Where the adapter's own commands leave the lines.
        b.set_lines(line::CLOCK, 0)
    }
}

/// The 1541's error number for a job error of [`Turbo::read`].
pub fn error_number(job_error: u8) -> u8 {
    job_error.saturating_add(18)
}

/// Which block of a track to ask for next so that the drive waits least for it: the first
/// wanted one that has not begun to pass the head when the request arrives.
///
/// `wanted[s]`: block `s` of the track is still to be read. `last`: the block read before on
/// this track, and the milliseconds since its status byte came (the drive had just read it
/// then). Without it the first wanted block is as good as any.
///
/// In the time a block takes to cross USB, a dozen others pass the head; asking for them in
/// their order (0, 1, 2 ...) would cost a whole turn of the disk for each. `lead`: how many
/// more to skip for the time the drive and the request take ([`LEAD`]).
pub fn next_sector(wanted: &[bool], last: Option<(u8, u32)>, lead: u32) -> Option<u8> {
    let n = wanted.len() as u32;
    if n == 0 {
        return None;
    }
    let first = match last {
        None => 0,
        // Behind the block read last, the blocks that have passed since, and the lead.
        Some((s, ms)) => s as u32 + 1 + ((ms % TURN_MS) * n).div_ceil(TURN_MS) + lead,
    };
    (0..n).map(|i| (first + i) % n).find(|&s| wanted[s as usize]).map(|s| s as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_programs_begin_where_the_loop_calls_them() {
        // The loop calls the transfer at fixed addresses: $0700 get track and sector, $0709 send
        // a byte, $070C send a block, $070F the start. The first five are jumps.
        for i in 0..5 {
            assert_eq!(S2[i * 3], 0x4c, "jump {i}");
            assert_eq!(S2[i * 3 + 2], 0x07);
        }
        // `init`: LDA #$04, BIT $1800.
        assert_eq!(S2[15..20], [0xa9, 0x04, 0x2c, 0x00, 0x18]);
        // The loop: JMP main at $0500 (the job), JSR $070F at $0503 (`U4`).
        assert_eq!(TURBO_READ[0], 0x4c);
        assert_eq!(TURBO_READ[3..6], [0x20, 0x0f, 0x07]);
        // Both fit a buffer of the drive, and the ROM's retry routine ($37 bytes) fits behind the
        // loop.
        assert!(S2.len() <= 256 && TURBO_READ.len() + 0x38 <= 256);
        assert_eq!((S2_AT, TURBO_READ_AT), (0x0700, 0x0500));
    }

    #[test]
    fn the_next_block_is_one_the_head_has_not_reached() {
        let all = [true; 21];
        assert_eq!(next_sector(&all, None, 1), Some(0));
        // 100 ms after block 0 was read, half a turn: 11 blocks passed (rounded up), one spare.
        assert_eq!(next_sector(&all, Some((0, 100)), 1), Some(13));
        // A whole turn and a bit later the head is where it was.
        assert_eq!(next_sector(&all, Some((0, 205)), 1), Some(3));
        // Around the end of the track.
        assert_eq!(next_sector(&all, Some((15, 100)), 1), Some(7));
        // Only wanted ones.
        let mut some = [false; 21];
        some[4] = true;
        some[20] = true;
        assert_eq!(next_sector(&some, Some((0, 100)), 1), Some(20));
        assert_eq!(next_sector(&some, Some((20, 0)), 1), Some(4));
        assert_eq!(next_sector(&[false; 17], Some((3, 10)), 1), None);
        assert_eq!(next_sector(&[], None, 1), None);
        // A longer lead.
        assert_eq!(next_sector(&all, Some((0, 100)), 3), Some(15));
    }
}

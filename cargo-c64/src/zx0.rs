//! Packing data in the ZX0 format (version 2, forward), for `c64-crunch` on the C64 (ADR 0060).
//!
//! ZX0 has three kinds of blocks, told apart by one bit: bytes as they are ("literals"), a copy from the same distance back
//! as the last copy, and a copy from a new distance. Lengths and the high part of a distance are Elias gamma codes, their
//! bits interlaced with "one more" bits. The packer finds the shortest of all possible ways to say the data (an optimal
//! parse): for every place and every distance back, the cheapest way to get there.
//!
//! The parser and the writer are a translation into Rust of the reference compressor, `optimize.c` and `compress.c`
//! (<https://github.com/einar-saukas/ZX0>), under its license:
//!
//! > (c) Copyright 2021 by Einar Saukas. All rights reserved.
//! >
//! > Redistribution and use in source and binary forms, with or without modification, are permitted provided that the
//! > following conditions are met:
//! > * Redistributions of source code must retain the above copyright notice, this list of conditions and the following
//! >   disclaimer.
//! > * Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following
//! >   disclaimer in the documentation and/or other materials provided with the distribution.
//! > * The name of its author may not be used to endorse or promote products derived from this software without specific
//! >   prior written permission.
//! >
//! > THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES,
//! > INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
//! > DISCLAIMED. IN NO EVENT SHALL <COPYRIGHT HOLDER> BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY,
//! > OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
//! > DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT,
//! > STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE,
//! > EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//!
//! Changed in the translation: blocks live in a vector and point to each other by number (the C version keeps a pool of
//! blocks with the same reference counts); the "classic" and "backwards" variants are left out; no output while it works.

/// The farthest a copy can reach back.
pub const MAX_DISTANCE: usize = 32640;
/// The "quick" limit of the reference compressor: much faster, a little bigger.
pub const QUICK_DISTANCE: usize = 2176;

const INITIAL_OFFSET: i32 = 1;
const NONE: u32 = u32::MAX;

/// One step of a way through the data: it ends at `index`; `offset` 0 means literals, else a copy from that distance.
/// `chain` is the step before, `bits` what the way costs up to here.
#[derive(Clone, Copy)]
struct Block {
    chain: u32,
    ghost: u32,
    bits: i32,
    index: i32,
    offset: i32,
    references: u32,
}

/// The blocks, with the ones nobody refers to any more in a list for reuse (the "ghosts").
struct Pool {
    blocks: Vec<Block>,
    ghosts: u32,
}

impl Pool {
    fn allocate(&mut self, bits: i32, index: i32, offset: i32, chain: u32) -> u32 {
        let ptr = if self.ghosts != NONE {
            let p = self.ghosts;
            self.ghosts = self.blocks[p as usize].ghost;
            // The block given back lets go of the one before it only now.
            let old = self.blocks[p as usize].chain;
            if old != NONE {
                self.release(old);
            }
            p
        } else {
            self.blocks.push(Block { chain: NONE, ghost: NONE, bits: 0, index: 0, offset: 0, references: 0 });
            (self.blocks.len() - 1) as u32
        };
        if chain != NONE {
            self.blocks[chain as usize].references += 1;
        }
        self.blocks[ptr as usize] = Block { chain, ghost: NONE, bits, index, offset, references: 0 };
        ptr
    }

    fn release(&mut self, b: u32) {
        let block = &mut self.blocks[b as usize];
        block.references -= 1;
        if block.references == 0 {
            block.ghost = self.ghosts;
            self.ghosts = b;
        }
    }

    /// Lets `slot` refer to `chain` instead of what it referred to.
    fn assign(&mut self, slot: &mut u32, chain: u32) {
        self.blocks[chain as usize].references += 1;
        if *slot != NONE {
            self.release(*slot);
        }
        *slot = chain;
    }

    fn get(&self, b: u32) -> &Block {
        &self.blocks[b as usize]
    }
}

fn offset_ceiling(index: i32, limit: i32) -> i32 {
    if index > limit {
        limit
    } else if index < INITIAL_OFFSET {
        INITIAL_OFFSET
    } else {
        index
    }
}

fn elias_gamma_bits(mut value: i32) -> i32 {
    let mut bits = 1;
    loop {
        value >>= 1;
        if value == 0 {
            return bits;
        }
        bits += 2;
    }
}

/// The cheapest way through `data`: the pool, and the number of its last step.
fn optimize(data: &[u8], limit: usize) -> (Pool, u32) {
    let size = data.len() as i32;
    let limit = limit as i32;
    let mut pool = Pool { blocks: Vec::new(), ghosts: NONE };
    let max = offset_ceiling(size - 1, limit) as usize;
    let mut last_literal = vec![NONE; max + 1];
    let mut last_match = vec![NONE; max + 1];
    let mut optimal = vec![NONE; data.len()];
    let mut match_length = vec![0i32; max + 1];
    let mut best_length = vec![0i32; data.len().max(3)];
    if size > 2 {
        best_length[2] = 2;
    }
    // A step before the beginning: a copy from distance 1 that ends at -1.
    let start = pool.allocate(-1, -1, INITIAL_OFFSET, NONE);
    pool.assign(&mut last_match[INITIAL_OFFSET as usize], start);

    for index in 0..size {
        let i = index as usize;
        let mut best_length_size = 2;
        let max_offset = offset_ceiling(index, limit);
        for offset in 1..=max_offset {
            let o = offset as usize;
            if index != 0 && index >= offset && data[i] == data[i - o] {
                // A copy from the last distance, after literals.
                if last_literal[o] != NONE {
                    let before = *pool.get(last_literal[o]);
                    let length = index - before.index;
                    let bits = before.bits + 1 + elias_gamma_bits(length);
                    let b = pool.allocate(bits, index, offset, last_literal[o]);
                    pool.assign(&mut last_match[o], b);
                    if optimal[i] == NONE || pool.get(optimal[i]).bits > bits {
                        let m = last_match[o];
                        pool.assign(&mut optimal[i], m);
                    }
                }
                // A copy from a new distance.
                match_length[o] += 1;
                if match_length[o] > 1 {
                    if best_length_size < match_length[o] {
                        let bl = best_length[best_length_size as usize];
                        let mut bits = pool.get(optimal[i - bl as usize]).bits + elias_gamma_bits(bl - 1);
                        loop {
                            best_length_size += 1;
                            let bits2 = pool.get(optimal[i - best_length_size as usize]).bits + elias_gamma_bits(best_length_size - 1);
                            if bits2 <= bits {
                                best_length[best_length_size as usize] = best_length_size;
                                bits = bits2;
                            } else {
                                best_length[best_length_size as usize] = best_length[best_length_size as usize - 1];
                            }
                            if best_length_size >= match_length[o] {
                                break;
                            }
                        }
                    }
                    let length = best_length[match_length[o] as usize];
                    let from = optimal[i - length as usize];
                    let bits = pool.get(from).bits + 8 + elias_gamma_bits((offset - 1) / 128 + 1) + elias_gamma_bits(length - 1);
                    let lm = last_match[o];
                    if lm == NONE || pool.get(lm).index != index || pool.get(lm).bits > bits {
                        let b = pool.allocate(bits, index, offset, from);
                        pool.assign(&mut last_match[o], b);
                        if optimal[i] == NONE || pool.get(optimal[i]).bits > bits {
                            let m = last_match[o];
                            pool.assign(&mut optimal[i], m);
                        }
                    }
                }
            } else {
                // Literals after a copy from this distance.
                match_length[o] = 0;
                if last_match[o] != NONE {
                    let before = *pool.get(last_match[o]);
                    let length = index - before.index;
                    let bits = before.bits + 1 + elias_gamma_bits(length) + length * 8;
                    let b = pool.allocate(bits, index, 0, last_match[o]);
                    pool.assign(&mut last_literal[o], b);
                    if optimal[i] == NONE || pool.get(optimal[i]).bits > bits {
                        let l = last_literal[o];
                        pool.assign(&mut optimal[i], l);
                    }
                }
            }
        }
    }
    let last = optimal[data.len() - 1];
    (pool, last)
}

/// Writes bits into bytes as the C64 reads them: the highest bit first, a byte of bits taken when needed, between the
/// data bytes. After a new distance, the first bit of the length is the lowest bit of its low byte ("backtrack").
struct Writer {
    out: Vec<u8>,
    bit_index: usize,
    bit_mask: u8,
    backtrack: bool,
    /// How far reading the packed data may run ahead of writing (for unpacking in place).
    diff: i32,
    delta: i32,
}

impl Writer {
    fn byte(&mut self, value: u8) {
        self.out.push(value);
        self.diff -= 1;
    }

    fn bit(&mut self, value: bool) {
        if self.backtrack {
            if value {
                *self.out.last_mut().expect("a byte before") |= 1;
            }
            self.backtrack = false;
        } else {
            if self.bit_mask == 0 {
                self.bit_mask = 128;
                self.bit_index = self.out.len();
                self.byte(0);
            }
            if value {
                self.out[self.bit_index] |= self.bit_mask;
            }
            self.bit_mask >>= 1;
        }
    }

    /// Interlaced Elias gamma: for each bit after the highest one, a 0 ("more") and the bit; then a 1.
    fn gamma(&mut self, value: i32, invert: bool) {
        let mut i = 2;
        while i <= value {
            i <<= 1;
        }
        i >>= 1;
        loop {
            i >>= 1;
            if i == 0 {
                break;
            }
            self.bit(false);
            self.bit((value & i != 0) != invert);
        }
        self.bit(true);
    }

    fn read(&mut self, n: i32) {
        self.diff += n;
        self.delta = self.delta.max(self.diff);
    }
}

/// Packed data, and how many bytes its end must lie behind the end of the unpacked data to unpack it in place.
pub struct Packed {
    pub data: Vec<u8>,
    pub delta: usize,
}

/// Packs `data` (1 to 65,536 bytes), with copies from up to `limit` bytes back ([`MAX_DISTANCE`] or
/// [`QUICK_DISTANCE`]).
pub fn pack(data: &[u8], limit: usize) -> Result<Packed, String> {
    if data.is_empty() {
        return Err("there is nothing to pack: the file is empty".into());
    }
    if data.len() > 65536 {
        return Err(format!("{} bytes are more than the C64 has (64 KB)", data.len()));
    }
    let limit = limit.clamp(1, MAX_DISTANCE);
    let (pool, last) = optimize(data, limit);
    // The way, from the beginning.
    let mut steps = Vec::new();
    let mut b = last;
    while b != NONE {
        steps.push(*pool.get(b));
        b = pool.get(b).chain;
    }
    steps.reverse();
    let size = ((steps.last().expect("one step").bits + 25) / 8) as usize;
    let mut w = Writer { out: Vec::with_capacity(size), bit_index: 0, bit_mask: 0, backtrack: true, diff: size as i32 - data.len() as i32, delta: 0 };
    let mut input = 0usize;
    let mut last_offset = INITIAL_OFFSET;
    for pair in steps.windows(2) {
        let (prev, step) = (pair[0], pair[1]);
        let length = step.index - prev.index;
        if step.offset == 0 {
            w.bit(false);
            w.gamma(length, false);
            for _ in 0..length {
                w.byte(data[input]);
                input += 1;
                w.read(1);
            }
        } else if step.offset == last_offset {
            w.bit(false);
            w.gamma(length, false);
            input += length as usize;
            w.read(length);
        } else {
            w.bit(true);
            w.gamma((step.offset - 1) / 128 + 1, true);
            w.byte(((127 - (step.offset - 1) % 128) << 1) as u8);
            w.backtrack = true;
            w.gamma(length - 1, false);
            input += length as usize;
            w.read(length);
            last_offset = step.offset;
        }
    }
    // The end: a new distance whose high part is 256.
    w.bit(true);
    w.gamma(256, true);
    if w.out.len() != size || input != data.len() {
        return Err(format!("zx0: {} bytes written instead of {size}, {input} of {} read (a mistake in cargo-c64)", w.out.len(), data.len()));
    }
    Ok(Packed { data: w.out, delta: w.delta.max(0) as usize })
}

/// Unpacks ZX0 data (version 2, forward): what the 6502 code of `c64-crunch` does, for tests and for checking.
pub fn unpack(packed: &[u8]) -> Result<Vec<u8>, String> {
    unpack_at(packed, None)
}

/// Unpacks; with `Some(start)`, as if the packed data lay at `start` in the memory the unpacked data is written to from
/// 0, and fails if a byte would be written where the packed data hasn't been read yet.
fn unpack_at(packed: &[u8], start: Option<usize>) -> Result<Vec<u8>, String> {
    struct Reader<'a> {
        data: &'a [u8],
        at: usize,
        mask: u8,
        value: u8,
        backtrack: bool,
        last: u8,
    }
    impl Reader<'_> {
        fn byte(&mut self) -> Result<u8, String> {
            let b = *self.data.get(self.at).ok_or("zx0: the packed data ends too early")?;
            self.at += 1;
            self.last = b;
            Ok(b)
        }
        fn bit(&mut self) -> Result<bool, String> {
            if self.backtrack {
                self.backtrack = false;
                return Ok(self.last & 1 != 0);
            }
            self.mask >>= 1;
            if self.mask == 0 {
                self.mask = 128;
                self.value = self.byte()?;
            }
            Ok(self.value & self.mask != 0)
        }
        fn gamma(&mut self, invert: bool) -> Result<u32, String> {
            let mut value = 1u32;
            while !self.bit()? {
                value = value << 1 | (self.bit()? != invert) as u32;
                if value > 0x10000 {
                    return Err("zx0: a length that is too long".into());
                }
            }
            Ok(value)
        }
    }
    let mut r = Reader { data: packed, at: 0, mask: 0, value: 0, backtrack: false, last: 0 };
    let mut out: Vec<u8> = Vec::new();
    let mut last_offset = 1usize;
    // Writing at `out.len()` mustn't reach the packed data from `start + read` on.
    let room = |out: &Vec<u8>, read: usize| match start {
        Some(start) if out.len() >= start + read => Err(format!("zx0: unpacking in place would write over byte {read} of the packed data before reading it")),
        _ => Ok(()),
    };
    let copy = |out: &mut Vec<u8>, offset: usize, length: u32, read: usize| -> Result<(), String> {
        if offset > out.len() {
            return Err(format!("zx0: a copy from {offset} bytes back, after only {}", out.len()));
        }
        for _ in 0..length {
            room(out, read)?;
            out.push(out[out.len() - offset]);
        }
        Ok(())
    };
    'literals: loop {
        let length = r.gamma(false)?;
        for _ in 0..length {
            let b = r.byte()?;
            room(&out, r.at)?;
            out.push(b);
        }
        if !r.bit()? {
            let length = r.gamma(false)?;
            copy(&mut out, last_offset, length, r.at)?;
            if !r.bit()? {
                continue 'literals;
            }
        }
        loop {
            let high = r.gamma(true)?;
            if high == 256 {
                if r.at != packed.len() {
                    return Err(format!("zx0: {} bytes after the end", packed.len() - r.at));
                }
                return Ok(out);
            }
            last_offset = (high * 128 - (r.byte()? >> 1) as u32) as usize;
            r.backtrack = true;
            let length = r.gamma(false)? + 1;
            copy(&mut out, last_offset, length, r.at)?;
            if !r.bit()? {
                continue 'literals;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A little random generator, the same every time.
    fn random(seed: &mut u32) -> u32 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 17;
        *seed ^= *seed << 5;
        *seed
    }

    fn around(data: &[u8], limit: usize) -> Packed {
        let p = pack(data, limit).unwrap();
        assert_eq!(unpack(&p.data).unwrap(), data, "{} bytes", data.len());
        p
    }

    #[test]
    fn kinds_of_data() {
        let mut seed = 1;
        let noise: Vec<u8> = (0..3000).map(|_| random(&mut seed) as u8).collect();
        let text = b"The C64 has 64 KB of memory, and the 1541 has 2 KB. The C64 has a SID, the 1541 has none. ".repeat(40);
        let zeros = vec![0u8; 10000];
        let mut mixed = Vec::new();
        for n in 0..4000u32 {
            mixed.push(if random(&mut seed) % 4 == 0 { random(&mut seed) as u8 } else { (n / 7) as u8 });
        }
        for data in [&[42u8][..], &[1, 2], &[7, 7, 7], &noise, &text, &zeros, &mixed] {
            around(data, MAX_DISTANCE);
            around(data, QUICK_DISTANCE);
        }
        // Zeros pack to almost nothing, noise grows a little.
        assert!(around(&zeros, MAX_DISTANCE).data.len() < 20);
        assert!(around(&noise, MAX_DISTANCE).data.len() < noise.len() + noise.len() / 64 + 8);
        assert!(around(&text, MAX_DISTANCE).data.len() < 200);
    }

    #[test]
    fn far_copies() {
        // A block that comes again 20,000 bytes later: only the full distance finds it.
        let mut seed = 7;
        let block: Vec<u8> = (0..2000).map(|_| random(&mut seed) as u8).collect();
        let mut data = block.clone();
        data.extend((0..18000).map(|_| random(&mut seed) as u8));
        data.extend(&block);
        let far = around(&data, MAX_DISTANCE).data.len();
        let near = around(&data, QUICK_DISTANCE).data.len();
        assert!(far + 1900 < near, "{far} {near}");
    }

    #[test]
    fn many_random_sizes() {
        let mut seed = 99;
        for _ in 0..200 {
            let len = 1 + random(&mut seed) as usize % 600;
            let symbols = 1 + random(&mut seed) % 20;
            let data: Vec<u8> = (0..len).map(|_| (random(&mut seed) % symbols) as u8).collect();
            around(&data, MAX_DISTANCE);
        }
    }

    #[test]
    fn in_place() {
        // With the packed data ending `delta` bytes behind the unpacked data, reading never falls behind writing.
        let mut seed = 3;
        let data: Vec<u8> = (0..5000).map(|n| if n % 3 == 0 { random(&mut seed) as u8 } else { (n / 50) as u8 }).collect();
        let p = around(&data, MAX_DISTANCE);
        let start = data.len() + p.delta - p.data.len();
        assert_eq!(unpack_at(&p.data, Some(start)).unwrap(), data);
        // One byte less, and it doesn't work.
        assert!(unpack_at(&p.data, Some(start - 1)).is_err());
        assert!(p.delta < 16, "{}", p.delta);
    }

    /// The data of the C64's test `crunch_unpack` (c64-rs/tests/src/bin), made the same way there.
    pub fn test_data() -> Vec<(&'static str, Vec<u8>)> {
        let mut seed = 1;
        let noise: Vec<u8> = (0..1000).map(|_| random(&mut seed) as u8).collect();
        let mut runs = vec![0u8; 3000];
        runs.extend((0..700u32).map(|n| b'A' + (n % 26) as u8));
        let mut seed = 7;
        let block: Vec<u8> = (0..600).map(|_| random(&mut seed) as u8).collect();
        let mut far = block.clone();
        far.extend((0..4000u32).map(|n| (n / 7) as u8));
        far.extend(&block);
        let text = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../c64-rs/tests/packed/text.txt")).unwrap();
        vec![("noise", noise), ("runs", runs), ("far", far), ("text", text)]
    }

    /// The packed files of the C64's test are what `pack` makes now. `UPDATE_PACKED=1` writes them.
    #[test]
    fn test_files_for_the_c64() {
        for (name, data) in test_data() {
            let mut file = (data.len() as u16).to_le_bytes().to_vec();
            file.extend(around(&data, MAX_DISTANCE).data);
            let path = format!("{}/../c64-rs/tests/packed/{name}.packed", env!("CARGO_MANIFEST_DIR"));
            if std::env::var_os("UPDATE_PACKED").is_some() {
                std::fs::write(&path, &file).unwrap();
            }
            assert!(std::fs::read(&path).ok() == Some(file), "{path} is old: UPDATE_PACKED=1 cargo test -p cargo-c64 zx0");
        }
    }

    #[test]
    fn errors() {
        assert!(pack(&[], MAX_DISTANCE).is_err());
        assert!(unpack(&[]).is_err());
        assert!(unpack(&[0x80]).is_err());
        let p = pack(b"hello hello hello", MAX_DISTANCE).unwrap();
        let mut longer = p.data.clone();
        longer.push(0);
        assert!(unpack(&longer).is_err());
        assert!(unpack(&p.data[..p.data.len() - 1]).is_err());
    }
}

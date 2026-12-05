//! ChaCha20 (RFC 8439) and a random generator built on it with "fast key
//! erasure" (D. J. Bernstein, 2017): every request first derives the next
//! key from the keystream, so a later compromise of the state does not
//! reveal earlier output. The kernel seeds it from RDSEED/RDRAND and
//! re-seeds it now and then (`kernel/src/random.rs`, ADR 0028 N6).

#![no_std]

const SIGMA: [u32; 4] = [0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574];

#[inline(always)]
fn quarter(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(16);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(12);
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(8);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(7);
}

/// One 64-byte ChaCha20 block (RFC 8439 section 2.3).
pub fn block(key: &[u32; 8], counter: u32, nonce: &[u32; 3]) -> [u8; 64] {
    let mut init = [0u32; 16];
    init[..4].copy_from_slice(&SIGMA);
    init[4..12].copy_from_slice(key);
    init[12] = counter;
    init[13..].copy_from_slice(nonce);
    let mut s = init;
    for _ in 0..10 {
        quarter(&mut s, 0, 4, 8, 12);
        quarter(&mut s, 1, 5, 9, 13);
        quarter(&mut s, 2, 6, 10, 14);
        quarter(&mut s, 3, 7, 11, 15);
        quarter(&mut s, 0, 5, 10, 15);
        quarter(&mut s, 1, 6, 11, 12);
        quarter(&mut s, 2, 7, 8, 13);
        quarter(&mut s, 3, 4, 9, 14);
    }
    let mut out = [0u8; 64];
    for i in 0..16 {
        out[i * 4..i * 4 + 4].copy_from_slice(&s[i].wrapping_add(init[i]).to_le_bytes());
    }
    out
}

/// Little-endian words of a 32-byte key.
pub fn key_words(k: &[u8; 32]) -> [u32; 8] {
    core::array::from_fn(|i| u32::from_le_bytes([k[i * 4], k[i * 4 + 1], k[i * 4 + 2], k[i * 4 + 3]]))
}

/// The generator: a 256-bit key, replaced at every request.
pub struct Rng {
    key: [u32; 8],
}

/// Bytes per key: the 32-bit block counter is never near wrapping.
const CHUNK: usize = 64 * 1024;

impl Rng {
    pub fn new(seed: &[u8; 32]) -> Rng {
        let mut r = Rng { key: key_words(seed) };
        r.rekey();
        r
    }

    /// Block 0 of the current key becomes the next key.
    fn rekey(&mut self) {
        let b = block(&self.key, 0, &[0; 3]);
        let mut k = [0u8; 32];
        k.copy_from_slice(&b[..32]);
        self.key = key_words(&k);
    }

    /// Mixes fresh entropy into the key (the old key stays part of it, so
    /// weak entropy never makes the state weaker).
    pub fn reseed(&mut self, entropy: &[u8; 32]) {
        for (k, e) in self.key.iter_mut().zip(key_words(entropy)) {
            *k ^= e;
        }
        self.rekey();
    }

    /// Fills `out`: the next key is taken first (block 0), the output comes
    /// from blocks 1.., then the old key is gone.
    pub fn fill(&mut self, out: &mut [u8]) {
        for chunk in out.chunks_mut(CHUNK) {
            let key = self.key;
            self.rekey();
            for (i, part) in chunk.chunks_mut(64).enumerate() {
                let b = block(&key, i as u32 + 1, &[0; 3]);
                part.copy_from_slice(&b[..part.len()]);
            }
        }
        if out.is_empty() {
            self.rekey();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> [u8; 64] {
        let v: [u8; 64] = core::array::from_fn(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap());
        v
    }

    /// RFC 8439 section 2.3.2.
    #[test]
    fn rfc8439_block_test_vector() {
        let k: [u8; 32] = core::array::from_fn(|i| i as u8);
        let nonce = [0x0900_0000u32, 0x4a00_0000, 0];
        let want = hex("10f1e7e4d13b5915500fdd1fa32071c4c7d1f4c733c068030422aa9ac3d46c4ed2826446079faa0914c2d705d98b02a2b5129cd1de164eb9cbd083e8a2503c4e");
        assert_eq!(block(&key_words(&k), 1, &nonce), want);
    }

    /// RFC 8439 appendix A.1, test vector 1 (all zero).
    #[test]
    fn rfc8439_all_zero_vector() {
        let want = hex("76b8e0ada0f13d90405d6ae55386bd28bdd219b8a08ded1aa836efcc8b770dc7da41597c5157488d7724e03fb8d84a376a43b8f41518a11cc387b669b2ee6586");
        assert_eq!(block(&[0; 8], 0, &[0; 3]), want);
    }

    #[test]
    fn output_differs_per_request_and_per_seed() {
        let mut a = Rng::new(&[1; 32]);
        let mut x = [0u8; 100];
        let mut y = [0u8; 100];
        a.fill(&mut x);
        a.fill(&mut y);
        assert_ne!(x, y);
        let mut b = Rng::new(&[2; 32]);
        b.fill(&mut y);
        assert_ne!(x, y);
        // Same seed, same stream (deterministic given the seed).
        let mut c = Rng::new(&[1; 32]);
        c.fill(&mut y);
        assert_eq!(x, y);
        // Entropy matters: two generators in the same state, one reseeded
        // with zeros (only a re-key), one with real bytes, diverge.
        let mut d = Rng::new(&[1; 32]);
        d.fill(&mut y);
        c.reseed(&[0; 32]);
        d.reseed(&[9; 32]);
        let mut z = [0u8; 100];
        c.fill(&mut z);
        d.fill(&mut y);
        assert_ne!(z, y, "entropy given to reseed made no difference");
        // A zero reseed is one re-key: the same as one more request.
        a.fill(&mut y);
        assert_eq!(z, y);
    }

    #[test]
    fn large_fill_crosses_chunks_without_repeating() {
        let mut r = Rng::new(&[7; 32]);
        let mut v = [0u8; 3 * CHUNK + 5];
        r.fill(&mut v);
        assert_ne!(v[..64], v[CHUNK..CHUNK + 64]);
        let ones: u32 = v.iter().map(|b| b.count_ones()).sum();
        let n = (v.len() * 8) as f64;
        assert!(((ones as f64) - n / 2.0).abs() < 4.0 * (n / 4.0).sqrt(), "{ones} ones in {n} bits");
    }
}

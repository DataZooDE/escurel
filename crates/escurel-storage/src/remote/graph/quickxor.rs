//! The `quickXorHash` a document library reports for a file's content.
//!
//! Used for one thing only: to tell whether the bytes the store kept after
//! our write are the bytes we sent (the store rewrites some file types on
//! upload). A match lets the client take the SHA-256 of what it sent instead
//! of downloading the version again; a mismatch, or no hash at all, makes it
//! download. The hash is not cryptographic, so it never stands in for a
//! SHA-256 of content someone else wrote.
//!
//! The algorithm: a 160-bit ring; byte `i` is XORed in at bit `11 * i mod
//! 160` (little-endian, wrapping); the input length as a little-endian
//! 64-bit number is XORed into the last 8 of the 20 bytes; base64.

use base64::Engine;

const WIDTH_BITS: usize = 160;
const SHIFT: usize = 11;

/// The base64 `quickXorHash` of `data`.
#[must_use]
pub fn quick_xor_hash(data: &[u8]) -> String {
    let mut ring = [0u8; WIDTH_BITS / 8];
    let mut pos = 0usize;
    for &byte in data {
        let (cell, offset) = (pos / 8, pos % 8);
        // The byte spans at most two ring bytes; the second wraps to 0.
        ring[cell] ^= byte << offset;
        if offset > 0 {
            ring[(cell + 1) % ring.len()] ^= byte >> (8 - offset);
        }
        pos = (pos + SHIFT) % WIDTH_BITS;
    }
    let len = (data.len() as u64).to_le_bytes();
    let at = ring.len() - len.len();
    for (i, b) in len.iter().enumerate() {
        ring[at + i] ^= b;
    }
    base64::engine::general_purpose::STANDARD.encode(ring)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The published reference shape: three 64-bit cells (the last holds 32
    /// bits), shifted in place. A second, independent implementation.
    fn reference(data: &[u8]) -> String {
        let mut cells = [0u64; 3];
        let mut shift = 0usize;
        for &b in data {
            let idx = shift / 64;
            let off = shift % 64;
            let last = idx == 2;
            let bits = if last { 32 } else { 64 };
            if off <= bits - 8 {
                cells[idx] ^= u64::from(b) << off;
            } else {
                let next = if last { 0 } else { idx + 1 };
                cells[idx] ^= u64::from(b) << off;
                cells[next] ^= u64::from(b) >> (bits - off);
            }
            shift = (shift + SHIFT) % WIDTH_BITS;
        }
        let mut out = [0u8; 20];
        out[..8].copy_from_slice(&cells[0].to_le_bytes());
        out[8..16].copy_from_slice(&cells[1].to_le_bytes());
        out[16..20].copy_from_slice(&cells[2].to_le_bytes()[..4]);
        for (i, b) in (data.len() as u64).to_le_bytes().iter().enumerate() {
            out[12 + i] ^= b;
        }
        base64::engine::general_purpose::STANDARD.encode(out)
    }

    #[test]
    fn known_values() {
        assert_eq!(quick_xor_hash(b""), "AAAAAAAAAAAAAAAAAAAAAAAAAAA=");
        assert_eq!(quick_xor_hash(&[0x4a]), "SgAAAAAAAAAAAAAAAQAAAAAAAAA=");
        assert_eq!(quick_xor_hash(&[0xe9]), "6QAAAAAAAAAAAAAAAQAAAAAAAAA=");
    }

    #[test]
    fn agrees_with_the_cell_implementation() {
        let mut data = Vec::new();
        let mut x: u32 = 0x1234_5678;
        for n in 0..2000usize {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            data.push((x & 0xff) as u8);
            if n % 37 == 0 || n < 50 {
                assert_eq!(quick_xor_hash(&data), reference(&data), "length {}", n + 1);
            }
        }
    }
}

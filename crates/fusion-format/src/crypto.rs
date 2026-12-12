//! Fusion 2.5 chunk cipher.
//!
//! Three strings (app name, copyright, editor file name) become a 256-byte
//! key. A modified RC4 key schedule turns that key into a permutation, and
//! every chunk is XORed with a fresh keystream from that permutation.
//!
//! The permutation is fixed per game, so the keystream only depends on the
//! chunk length. We generate it once for the longest chunk and reuse it.

pub const MAGIC_CHAR: u8 = 54;

#[inline]
fn rotate(value: u8) -> u8 {
    value.rotate_right(1)
}

/// UTF-16 code units to key bytes: low byte if non-zero, then high byte.
fn key_string(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() * 2);
    for ch in text.encode_utf16() {
        if ch & 0xFF != 0 {
            out.push((ch & 0xFF) as u8);
        }
        if ch >> 8 != 0 {
            out.push((ch >> 8) as u8);
        }
    }
    out
}

/// Build the 256-byte key. `magic` is the byte Fusion uses to seed it.
pub fn make_key(parts: [&str; 3]) -> [u8; 256] {
    let mut raw = Vec::with_capacity(512);
    for part in parts {
        raw.extend_from_slice(&key_string(part));
    }
    raw.truncate(254);
    let data_len = raw.len();

    let mut key = [0u8; 256];
    key[..data_len].copy_from_slice(&raw);

    let mut v = MAGIC_CHAR;
    let mut last = MAGIC_CHAR;
    for i in 0..=data_len {
        v = rotate(v);
        key[i] ^= v;
        last = last.wrapping_add(key[i].wrapping_mul((v & 1) + 2));
    }
    key[data_len + 1] = last;
    key
}

pub fn ksa(key: &[u8; 256]) -> [u8; 256] {
    let mut table = [0u8; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        *slot = i as u8;
    }
    let mut accum = MAGIC_CHAR;
    let mut hash = MAGIC_CHAR;
    let mut never_reset = true;
    let mut i2: u8 = 0;
    let mut k: usize = 0;

    for i in 0..256 {
        hash = rotate(hash);
        if never_reset {
            accum = accum.wrapping_add(if hash & 1 == 0 { 2 } else { 3 });
            accum = accum.wrapping_mul(key[k]);
        }
        if hash == key[k] {
            hash = rotate(MAGIC_CHAR);
            k = 0;
            never_reset = false;
        }
        i2 = i2
            .wrapping_add(hash ^ key[k])
            .wrapping_add(table[i]);
        table.swap(i, i2 as usize);
        k = (k + 1) & 0xFF;
    }
    table
}

/// A keystream that can be grown on demand and reused by every chunk.
pub struct KeyStream {
    table: [u8; 256],
    stream: Vec<u8>,
    state: [u8; 256],
    i: u8,
    j: u8,
}

impl KeyStream {
    pub fn new(table: [u8; 256]) -> Self {
        KeyStream { table, stream: Vec::new(), state: table, i: 0, j: 0 }
    }

    pub fn need(&mut self, n: usize) -> &[u8] {
        while self.stream.len() < n {
            self.i = self.i.wrapping_add(1);
            self.j = self.j.wrapping_add(self.state[self.i as usize]);
            self.state.swap(self.i as usize, self.j as usize);
            let idx = self.state[self.i as usize].wrapping_add(self.state[self.j as usize]);
            let byte = self.state[idx as usize];
            self.stream.push(byte);
        }
        &self.stream[..n]
    }

    pub fn xor(&mut self, data: &mut [u8]) {
        let n = data.len();
        // Take the keystream first; the borrow ends before the mutation.
        let copy: Vec<u8> = self.need(n).to_vec();
        for (d, k) in data.iter_mut().zip(copy) {
            *d ^= k;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keystream_is_deterministic() {
        let key = make_key(["Five Nights at Candy's 3", "", "C:/x.mfa"]);
        let table = ksa(&key);
        let mut a = KeyStream::new(table);
        let mut b = KeyStream::new(table);
        assert_eq!(a.need(64), b.need(64));
    }
}

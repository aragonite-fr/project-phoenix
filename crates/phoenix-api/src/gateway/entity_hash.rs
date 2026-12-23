#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EntityHashes {
    pub channels: String,
    pub roles: String,
    pub emojis: String,
    pub stickers: String,
}

impl EntityHashes {
    pub fn new(channels: &[u64], roles: &[u64], emojis: &[u64], stickers: &[u64]) -> Self {
        Self { channels: ids_hash(channels), roles: ids_hash(roles), emojis: ids_hash(emojis), stickers: ids_hash(stickers) }
    }
}

pub fn ids_hash(ids: &[u64]) -> String {
    let mut s: Vec<String> = ids.iter().map(u64::to_string).collect();
    s.sort_unstable();
    murmur3_32(s.join(",").as_bytes(), 0).to_string()
}

pub fn murmur3_32(key: &[u8], seed: u32) -> u32 {
    const C1: u32 = 0xcc9e_2d51;
    const C2: u32 = 0x1b87_3593;
    let mut h = seed;
    let (chunks, tail) = key.as_chunks::<4>();
    for c in chunks {
        let mut k = u32::from_le_bytes(*c);
        k = k.wrapping_mul(C1).rotate_left(15).wrapping_mul(C2);
        h ^= k;
        h = h.rotate_left(13).wrapping_mul(5).wrapping_add(0xe654_6b64);
    }
    if !tail.is_empty() {
        let mut k = 0u32;
        for (i, b) in tail.iter().enumerate() {
            k |= (*b as u32) << (8 * i);
        }
        h ^= k.wrapping_mul(C1).rotate_left(15).wrapping_mul(C2);
    }
    h ^= key.len() as u32;
    h ^= h >> 16;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^ (h >> 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn murmur3_matches_reference_vectors() {
        assert_eq!(murmur3_32(b"", 0), 0);
        assert_eq!(murmur3_32(b"", 1), 0x514e_28b7);
        assert_eq!(murmur3_32(b"test", 0), 0xba6b_d213);
        assert_eq!(murmur3_32(b"Hello, world!", 0), 0xc036_3e43);
        assert_eq!(murmur3_32(b"The quick brown fox jumps over the lazy dog", 0), 0x2e4f_f723);
    }

    #[test]
    fn ids_are_sorted_as_strings_like_the_client() {
        assert_eq!(ids_hash(&[9, 10]), murmur3_32(b"10,9", 0).to_string());
        assert_eq!(ids_hash(&[]), "0");
        assert_eq!(ids_hash(&[9, 10]), "1396332213");
        assert_eq!(ids_hash(&[1576039645127385188, 1403447573389381652]), "1178149578");
    }
}

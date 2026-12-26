//! Equality of the short texts that the writer compares for each statement.
//!
//! `==` on slices calls the C library's `memcmp`, and the call costs more than
//! comparing the few dozen bytes of an IRI or a label. These comparisons are
//! inlined, and take eight bytes at a time.

/// Inlined equality and prefix tests.
pub(super) trait TextEq {
    /// Whether `self` and `other` hold the same bytes.
    fn text_eq(&self, other: &Self) -> bool;

    /// Whether `self` begins with `prefix`.
    fn text_starts_with(&self, prefix: &Self) -> bool;
}

impl TextEq for [u8] {
    #[inline(always)]
    fn text_eq(&self, other: &Self) -> bool {
        self.len() == other.len() && Words::same(self, other)
    }

    #[inline(always)]
    fn text_starts_with(&self, prefix: &Self) -> bool {
        self.len() >= prefix.len() && Words::same(&self[..prefix.len()], prefix)
    }
}

impl TextEq for str {
    #[inline(always)]
    fn text_eq(&self, other: &Self) -> bool {
        self.as_bytes().text_eq(other.as_bytes())
    }

    #[inline(always)]
    fn text_starts_with(&self, prefix: &Self) -> bool {
        self.as_bytes().text_starts_with(prefix.as_bytes())
    }
}

/// Slices of equal length, read as machine words.
struct Words;

impl Words {
    const WIDTH: usize = 8;

    /// Compares from the end, where IRIs of one namespace differ.
    #[inline(always)]
    fn same(left: &[u8], right: &[u8]) -> bool {
        debug_assert_eq!(left.len(), right.len());
        let mut end = left.len();
        if end < Self::WIDTH {
            return left.iter().zip(right).all(|(a, b)| a == b);
        }
        while end >= Self::WIDTH {
            if Self::word(left, end - Self::WIDTH) != Self::word(right, end - Self::WIDTH) {
                return false;
            }
            end -= Self::WIDTH;
        }
        // The first `end` bytes remain: compare the first word, which overlaps.
        end == 0 || Self::word(left, 0) == Self::word(right, 0)
    }

    #[inline(always)]
    fn word(bytes: &[u8], at: usize) -> u64 {
        let mut word = [0; Self::WIDTH];
        word.copy_from_slice(&bytes[at..at + Self::WIDTH]);
        u64::from_ne_bytes(word)
    }
}

#[cfg(test)]
mod tests {
    use super::TextEq as _;

    #[test]
    fn every_length_and_position() {
        let base = b"http://example.org/resource/g12345678".as_slice();
        for length in 0..=base.len() {
            let text = &base[..length];
            assert!(text.text_eq(text));
            assert!(base.text_starts_with(text));
            for at in 0..length {
                let mut changed = text.to_vec();
                changed[at] ^= 1;
                assert!(!text.text_eq(&changed));
                assert!(!base.text_starts_with(&changed));
            }
        }
        assert!(!"ab".text_eq("abc"));
        assert!(!"ab".text_starts_with("abc"));
    }
}

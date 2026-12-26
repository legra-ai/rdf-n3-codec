//! When a name or a number that arrives in pieces is worth scanning again.

/// A token that runs past the buffered bytes and that a scan reads from its
/// start: a name, a word, a language tag or a number.
///
/// Scanning after each read would cost the square of the token's length when a
/// source delivers a few bytes at a time. Each byte is instead looked at once
/// for the end of the token, and a token without one is scanned again only when
/// it has doubled.
#[derive(Clone, Copy, Debug)]
pub(super) struct Unfinished {
    /// The bytes there were when the token was scanned last.
    scanned: usize,
    /// Where the search for the end goes on.
    searched: usize,
}

impl Unfinished {
    /// Tokens this short are scanned after every read.
    const SHORT: usize = 64;

    /// The token that has the bytes `token`, was scanned, and goes on.
    pub(super) fn new(token: &[u8]) -> Self {
        // The scan found no end in these bytes, but the last one may be the
        // backslash of an escape.
        let last = token.len().saturating_sub(1);
        let backslashes = token[..last]
            .iter()
            .rev()
            .take_while(|byte| **byte == b'\\')
            .count();
        Self {
            scanned: token.len(),
            searched: last + backslashes % 2,
        }
    }

    /// Whether to scan `token`: always the first time, when nothing is known.
    pub(super) fn is_worth_scanning(known: &mut Option<Self>, token: &[u8]) -> bool {
        known.as_mut().is_none_or(|known| known.is_due(token))
    }

    /// Whether to scan `token`, the bytes there are of it now: it may be
    /// complete, or have doubled.
    fn is_due(&mut self, token: &[u8]) -> bool {
        if token.len() <= Self::SHORT || token.len() / 2 >= self.scanned {
            return true;
        }
        let ends: fn(u8) -> bool = match token[0] {
            b'@' => |byte| !byte.is_ascii_alphanumeric() && byte != b'-',
            b'0'..=b'9' | b'+' | b'-' | b'.' => |byte| !byte.is_ascii_digit(),
            // A blank node label ends at a colon.
            b'_' => |byte| byte == b':' || Self::follows_name(byte),
            _ => Self::follows_name,
        };
        while let Some(&byte) = token.get(self.searched) {
            self.searched += if byte == b'\\' { 2 } else { 1 };
            if ends(byte) {
                return true;
            }
        }
        false
    }

    /// Whether `byte` ends any name. A backslash starts an escape in one.
    const fn follows_name(byte: u8) -> bool {
        byte.is_ascii()
            && !byte.is_ascii_alphanumeric()
            && !matches!(byte, b'_' | b'-' | b'.' | b':' | b'%' | b'\\')
    }
}

#[cfg(test)]
mod tests {
    use super::Unfinished;

    /// How often `token` is scanned when it arrives byte by byte, and
    /// whether it is at its last byte.
    fn scans(token: &str) -> (usize, bool) {
        let mut unfinished: Option<Unfinished> = None;
        let mut count = 0;
        let mut last = false;
        for length in 1..=token.len() {
            let token = &token.as_bytes()[..length];
            last = Unfinished::is_worth_scanning(&mut unfinished, token);
            if last {
                count += 1;
                unfinished = Some(Unfinished::new(token));
            }
        }
        (count, last)
    }

    #[test]
    fn a_token_is_scanned_a_logarithmic_number_of_times_and_at_its_end() {
        let long = "a".repeat(100_000);
        for token in [
            format!("e:{long} "),
            format!("e:{}<", "\\-.b".repeat(25_000)),
            format!(":{long}\\~!"),
            format!("{long}^"),
            format!("?{long};"),
            format!("_:{long}:"),
            format!("@en{};", "-abcdefg".repeat(12_500)),
            format!("1{}.", "0".repeat(100_000)),
            format!("1.{}E", "0".repeat(100_000)),
        ] {
            let (count, last) = scans(&token);
            assert!(last, "the end of {} is missed", &token[..5]);
            assert!(count < Unfinished::SHORT + 16, "{count} scans");
        }
    }
}

//! Strings and what `@` starts.

use super::{Scan, Scanner};
use crate::read::lexeme::Kind;

impl Scanner<'_> {
    pub(super) fn quoted(self) -> Scan {
        let quote = self.bytes[0];
        if self.awaits(1) {
            return Self::MORE;
        }
        if self.byte(1) != Some(quote) {
            return self.short_string(quote);
        }
        if self.awaits(2) {
            return Self::MORE;
        }
        if self.byte(2) == Some(quote) {
            self.long_string(quote)
        } else {
            Scan::token(Kind::ShortString, 2)
        }
    }

    fn short_string(self, quote: u8) -> Scan {
        let mut at = self.seen.max(1);
        loop {
            let Some(found) = self.find(at, |rest| memchr::memchr3(quote, b'\\', b'\n', rest))
            else {
                return self.unterminated(at.max(self.bytes.len()));
            };
            match self.bytes[found] {
                b'\\' if found + 1 >= self.bytes.len() => return self.unterminated(found),
                b'\\' => at = found + 2,
                b'\n' => return Self::UNTERMINATED,
                _ if memchr::memchr(b'\r', &self.bytes[..found]).is_some() => {
                    return Self::UNTERMINATED;
                }
                _ => return Scan::token(Kind::ShortString, found + 1),
            }
        }
    }

    fn long_string(self, quote: u8) -> Scan {
        let mut at = self.seen.max(3);
        loop {
            let Some(found) = self.find(at, |rest| memchr::memchr2(quote, b'\\', rest)) else {
                return self.unterminated(at.max(self.bytes.len()));
            };
            if self.bytes[found] == b'\\' {
                if found + 1 >= self.bytes.len() {
                    return self.unterminated(found);
                }
                at = found + 2;
                continue;
            }
            match (self.byte(found + 1), self.byte(found + 2)) {
                (Some(next), _) if next != quote => at = found + 1,
                (Some(_), Some(last)) if last != quote => at = found + 2,
                (Some(_), Some(_)) => return Scan::token(Kind::LongString, found + 3),
                _ => return self.unterminated(found),
            }
        }
    }

    fn find(&self, at: usize, search: impl Fn(&[u8]) -> Option<usize>) -> Option<usize> {
        let rest = self.bytes.get(at..)?;
        search(rest).map(|offset| at + offset)
    }

    const UNTERMINATED: Scan = Scan::expected("a closing quote");

    /// The bytes hold no end of the string; those before `at` need not be
    /// looked at again.
    fn unterminated(self, at: usize) -> Scan {
        if self.end {
            Self::UNTERMINATED
        } else {
            Scan::More { seen: at }
        }
    }

    /// `@` and a language tag. What the tag must look like beyond the
    /// grammar's letters and digits is checked when it is read.
    pub(super) fn language(self) -> Scan {
        let mut at = 1 + self.run(1, |byte| byte.is_ascii_alphabetic());
        if at == 1 && !self.awaits(at) {
            return Scan::expected("a language tag");
        }
        while self.byte(at) == Some(b'-') {
            let subtag = self.run(at + 1, |byte| byte.is_ascii_alphanumeric());
            if subtag == 0 {
                break;
            }
            at += 1 + subtag;
        }
        if self.awaits(at) || (self.byte(at) == Some(b'-') && self.awaits(at + 1)) {
            return Self::MORE;
        }
        if self.byte(at) == Some(b'-') && self.byte(at + 1) == Some(b'-') {
            let end = at + 2 + self.run(at + 2, |byte| byte.is_ascii_alphabetic());
            if self.awaits(end) {
                return Self::MORE;
            }
            return Scan::token(Kind::DirectedLanguage { dashes: at }, end);
        }
        Scan::token(Kind::Language, at)
    }

    /// `@` and a keyword.
    pub(super) fn at_word(self) -> Scan {
        let at = 1 + self.run(1, |byte| byte.is_ascii_alphabetic());
        if self.awaits(at) {
            Self::MORE
        } else if at == 1 {
            Scan::expected("a keyword after '@'")
        } else {
            Scan::token(Kind::AtWord, at)
        }
    }

    /// How many bytes from `at` on belong to a class.
    pub(super) fn run(&self, at: usize, class: impl Fn(&u8) -> bool) -> usize {
        self.bytes.get(at..).map_or(0, |rest| {
            rest.iter()
                .position(|byte| !class(byte))
                .unwrap_or(rest.len())
        })
    }
}

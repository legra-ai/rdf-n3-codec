//! Punctuation and operators.

use super::{Scan, Scanner};
use crate::read::lexeme::Kind;

impl Scanner<'_> {
    pub(super) const fn symbol(byte: u8) -> Scan {
        let kind = match byte {
            b';' => Kind::Semicolon,
            b',' => Kind::Comma,
            b'}' => Kind::CloseFormula,
            b'[' => Kind::OpenBracket,
            b']' => Kind::CloseBracket,
            b'(' => Kind::OpenList,
            b'!' => Kind::Forward,
            b'~' => Kind::Tilde,
            _ => return Scan::expected("an N3 token"),
        };
        Scan::token(kind, 1)
    }

    /// An operator that a second byte turns into another one.
    pub(super) fn pair(self, second: u8, both: Kind, first: Kind) -> Scan {
        if self.awaits(1) {
            Self::MORE
        } else if self.byte(1) == Some(second) {
            Scan::token(both, 2)
        } else {
            Scan::token(first, 1)
        }
    }

    /// `both`, which this byte and `second` make. It starts nothing else.
    pub(super) fn only_pair(self, second: u8, both: Kind, expected: &'static str) -> Scan {
        if self.awaits(1) {
            Self::MORE
        } else if self.byte(1) == Some(second) {
            Scan::token(both, 2)
        } else {
            Scan::expected(expected)
        }
    }

    /// `)`, or `)>>`.
    pub(super) fn close_parenthesis(self) -> Scan {
        if self.awaits(1) || self.byte(1) == Some(b'>') && self.awaits(2) {
            Self::MORE
        } else if (self.byte(1), self.byte(2)) == (Some(b'>'), Some(b'>')) {
            Scan::token(Kind::CloseTriple, 3)
        } else {
            Scan::token(Kind::CloseList, 1)
        }
    }

    pub(super) fn dot(self) -> Scan {
        if self.mode.separator {
            return Scan::token(Kind::Dot, 1);
        }
        if self.awaits(1) {
            return Self::MORE;
        }
        match self.byte(1) {
            Some(b'0'..=b'9') => self.number(),
            _ => Scan::token(Kind::Dot, 1),
        }
    }

    /// An IRI, or an operator that starts like one.
    pub(super) fn angle(self) -> Scan {
        if self.awaits(1) {
            return Self::MORE;
        }
        match self.byte(1) {
            Some(b'=') => self.operator_or_iri(Kind::ImpliedBy),
            Some(b'-') => self.operator_or_iri(Kind::Inverse),
            Some(b'<') if self.awaits(2) => Self::MORE,
            Some(b'<') if self.byte(2) == Some(b'(') => Scan::token(Kind::OpenTriple, 3),
            Some(b'<') => Scan::token(Kind::OpenReified, 2),
            _ => self.iri(),
        }
    }

    /// `<=` and `<-` can also start a relative IRI, such as `<=x>`. The
    /// longest match wins, as everywhere in the grammar.
    fn operator_or_iri(self, operator: Kind) -> Scan {
        let from = self.seen.max(2);
        let stop = self.bytes[from..].iter().position(|byte| {
            matches!(
                byte,
                0..=b' ' | b'<' | b'>' | b'"' | b'{' | b'}' | b'|' | b'^' | b'`'
            )
        });
        match stop {
            Some(at) if self.bytes[from + at] == b'>' => Scan::token(Kind::Iri, from + at + 1),
            Some(_) => Scan::token(operator, 2),
            None if self.end => Scan::token(operator, 2),
            None => Scan::More {
                seen: self.bytes.len(),
            },
        }
    }

    /// The text up to `>`; whether it is an IRI is checked when it is read.
    fn iri(self) -> Scan {
        let from = self.seen.max(1);
        match memchr::memchr2(b'>', b'\n', &self.bytes[from..]) {
            Some(at) if self.bytes[from + at] == b'>' => Scan::token(Kind::Iri, from + at + 1),
            None if !self.end => Scan::More {
                seen: self.bytes.len(),
            },
            _ => Scan::expected("an IRI in angle brackets"),
        }
    }
}

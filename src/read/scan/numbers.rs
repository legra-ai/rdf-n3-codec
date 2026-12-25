//! Numbers.

use super::{Scan, Scanner};
use crate::{
    read::lexeme::{Kind, Lexeme, Mode},
    vocabulary::Vocabulary,
};

impl Scanner<'_> {
    /// `[+-]? [0-9]+`, `[+-]? [0-9]* '.' [0-9]+`, or either with an exponent;
    /// with an exponent, digits before the period are enough.
    pub(super) fn number(self) -> Scan {
        let sign = usize::from(matches!(self.bytes[0], b'+' | b'-'));
        let whole = self.digits(sign);
        let mut at = sign + whole;
        let mut datatype = Vocabulary::Integer;
        if self.awaits(at) {
            return Self::MORE;
        }
        if self.byte(at) == Some(b'.') {
            let fraction = self.digits(at + 1);
            if self.awaits(at + 1 + fraction) {
                return Self::MORE;
            }
            if fraction > 0 {
                at += 1 + fraction;
                datatype = Vocabulary::Decimal;
            } else if whole > 0 {
                // `1.e5` is a double, and in `1.` the period ends a statement.
                return match self.exponent(at + 1) {
                    Err(more) => more,
                    Ok(Some(end)) => Scan::token(Kind::Number(Vocabulary::Double), end),
                    Ok(None) => Scan::token(Kind::Number(datatype), at),
                };
            }
        }
        if at == sign {
            return Scan::expected("a number");
        }
        match self.exponent(at) {
            Err(more) => more,
            Ok(Some(end)) => Scan::token(Kind::Number(Vocabulary::Double), end),
            Ok(None) => Scan::token(Kind::Number(datatype), at),
        }
    }

    fn digits(&self, at: usize) -> usize {
        self.run(at, u8::is_ascii_digit)
    }

    /// Where the exponent at `at` ends, if there is one.
    fn exponent(&self, at: usize) -> Result<Option<usize>, Scan> {
        if self.awaits(at) {
            return Err(Self::MORE);
        }
        if !matches!(self.byte(at), Some(b'e' | b'E')) {
            return Ok(None);
        }
        if self.awaits(at + 1) {
            return Err(Self::MORE);
        }
        let from = at + 1 + usize::from(matches!(self.byte(at + 1), Some(b'+' | b'-')));
        let digits = self.digits(from);
        if self.awaits(from + digits) {
            return Err(Self::MORE);
        }
        Ok((digits > 0).then_some(from + digits))
    }
}

/// A number as a token, for the writer.
pub(crate) struct NumberToken;

impl NumberToken {
    /// The datatype that `text` implies, if all of it is one number.
    pub(crate) fn datatype(text: &str) -> Option<Vocabulary> {
        let bytes = text.as_bytes();
        if !matches!(bytes.first()?, b'0'..=b'9' | b'+' | b'-' | b'.') {
            return None;
        }
        match Scanner::new(bytes, true, Mode::default(), 0).number() {
            Scan::Token(Lexeme {
                kind: Kind::Number(datatype),
                length,
            }) if length == bytes.len() => Some(datatype),
            _ => None,
        }
    }
}

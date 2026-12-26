//! The input after the front token, for facts that only it shows.

use super::window::Window;
use crate::{
    ReadError,
    read::{
        lexeme::{Kind, Lexeme, Mode},
        lines::LineBreaks,
        scan::{Scan, Scanner},
    },
};

/// How far the input after the front token is looked at. No byte is looked at
/// twice, however the input arrives.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Ahead {
    /// The bytes between the front token and the place reached.
    gap: usize,
    lines: LineBreaks,
    /// Whether that place is in a comment.
    comment: bool,
}

/// The token after the front token.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::read) enum Following {
    /// The word `id`.
    Id,
    Other,
}

impl Window {
    /// Whether an empty line follows the comment at the front. `None` if more
    /// input is needed.
    pub(in crate::read) fn empty_line_follows(
        &mut self,
        comment: Lexeme,
    ) -> Result<Option<bool>, ReadError> {
        let live = &self.buffer[self.start..self.filled];
        let mut rest = &live[comment.length + self.ahead.gap..];
        if self.ahead.gap == 0 && rest.first() == Some(&b'\x0c') {
            rest = &rest[1..];
            self.ahead.gap = 1;
        }
        for byte in rest {
            if !matches!(byte, b' ' | b'\t' | b'\r' | b'\n') {
                return Ok(Some(false));
            }
            self.ahead.lines.add(&[*byte]);
            self.ahead.gap += 1;
            if self.ahead.gap > self.limit {
                break;
            }
            if self.ahead.lines.empty_line() {
                return Ok(Some(true));
            }
        }
        self.check_gap()?;
        Ok(self.ended.then_some(false))
    }

    /// What follows the `[` at the front, after whitespace and comments. `None`
    /// if more input is needed.
    pub(in crate::read) fn following(
        &mut self,
        bracket: Lexeme,
    ) -> Result<Option<Following>, ReadError> {
        let live = &self.buffer[self.start..self.filled];
        let rest = loop {
            let rest = &live[bracket.length + self.ahead.gap..];
            if self.ahead.comment {
                let end = memchr::memchr3(b'\n', b'\r', b'\x0c', rest);
                self.ahead.gap += end.map_or(rest.len(), |end| end + 1);
                self.ahead.comment = end.is_none();
            } else {
                let space = Self::space(rest);
                self.ahead.gap += space;
                self.ahead.comment = rest.get(space) == Some(&b'#');
                if !self.ahead.comment {
                    break &rest[space..];
                }
            }
            if self.ahead.comment && self.start + bracket.length + self.ahead.gap == self.filled {
                break &[];
            }
        };
        self.check_gap()?;
        if rest.is_empty() {
            return Ok(self.ended.then_some(Following::Other));
        }
        if rest[0] != b'i' {
            return Ok(Some(Following::Other));
        }
        Ok(
            match Scanner::new(rest, self.ended, Mode::default(), 0).scan() {
                Scan::Token(Lexeme {
                    kind: Kind::Word,
                    length,
                }) if &rest[..length] == b"id" => Some(Following::Id),
                Scan::More { .. } if rest.len() <= self.limit.saturating_add(Self::LOOKAHEAD) => {
                    None
                }
                // The parser finds out what is wrong with it, if anything.
                _ => Some(Following::Other),
            },
        )
    }

    /// The bytes looked at stay in memory, so the limit of a token holds for
    /// them.
    const fn check_gap(&self) -> Result<(), ReadError> {
        if self.ahead.gap > self.limit {
            return Err(ReadError::TokenLimit { limit: self.limit });
        }
        Ok(())
    }
}

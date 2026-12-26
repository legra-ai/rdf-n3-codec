//! The input after the front token, for facts that only it shows.

use super::{unfinished::Unfinished, window::Window};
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
    /// How much of an incomplete token there is scanned.
    seen: usize,
    /// The same, for a token that is scanned from its start again.
    unfinished: Option<Unfinished>,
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
        let Some(rest) = self.after_front(bracket)? else {
            return Ok(None);
        };
        let rest = &self.buffer[rest..self.filled];
        if rest.first() != Some(&b'i') {
            return Ok(Some(Following::Other));
        }
        if !self.ended
            && rest.len() <= self.limit
            && !Unfinished::is_worth_scanning(&mut self.ahead.unfinished, rest)
        {
            return Ok(None);
        }
        Ok(
            match Scanner::new(rest, self.ended, Mode::default(), 0).scan() {
                Scan::Token(Lexeme {
                    kind: Kind::Word,
                    length,
                }) if &rest[..length] == b"id" => Some(Following::Id),
                Scan::More { .. } if rest.len() <= self.limit.saturating_add(Self::LOOKAHEAD) => {
                    self.ahead.unfinished = Some(Unfinished::new(rest));
                    None
                }
                // The parser finds out what is wrong with it, if anything.
                _ => Some(Following::Other),
            },
        )
    }

    /// The IRI in angle brackets that follows the prefix label at the front,
    /// after whitespace and comments. `None` if more input is needed, and
    /// `Some(None)` if something else follows.
    pub(in crate::read) fn following_iri(
        &mut self,
        label: Lexeme,
    ) -> Result<Option<Option<&[u8]>>, ReadError> {
        let Some(start) = self.after_front(label)? else {
            return Ok(None);
        };
        let rest = &self.buffer[start..self.filled];
        if rest.first() != Some(&b'<') {
            return Ok(Some(None));
        }
        Ok(
            match Scanner::new(rest, self.ended, Mode::default(), self.ahead.seen).scan() {
                Scan::Token(Lexeme {
                    kind: Kind::Iri,
                    length,
                }) if length <= self.limit => Some(Some(&rest[..length])),
                Scan::More { seen } if rest.len() <= self.limit.saturating_add(Self::LOOKAHEAD) => {
                    self.ahead.seen = seen;
                    None
                }
                // The parser finds out what is wrong with it.
                _ => Some(None),
            },
        )
    }

    /// Where the token after the front token starts in the buffer. `None` if
    /// more input is needed. At the end of the input no byte is there.
    fn after_front(&mut self, front: Lexeme) -> Result<Option<usize>, ReadError> {
        let live = &self.buffer[self.start..self.filled];
        let found = loop {
            let rest = &live[front.length + self.ahead.gap..];
            if self.ahead.comment {
                let end = memchr::memchr3(b'\n', b'\r', b'\x0c', rest);
                self.ahead.gap += end.map_or(rest.len(), |end| end + 1);
                self.ahead.comment = end.is_none();
            } else {
                let space = Self::space(rest);
                self.ahead.gap += space;
                self.ahead.comment = rest.get(space) == Some(&b'#');
                if !self.ahead.comment {
                    break rest.len() > space;
                }
            }
            if self.ahead.comment && front.length + self.ahead.gap == live.len() {
                break false;
            }
        };
        self.check_gap()?;
        Ok((found || self.ended).then_some(self.start + front.length + self.ahead.gap))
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

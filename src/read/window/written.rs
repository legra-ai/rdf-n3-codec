//! Tokens as they are written, comments among them.

use super::{
    ahead::Ahead,
    space::CommentPart,
    window::{Window, Within},
};
use crate::{
    ReadError,
    read::{
        lexeme::{Kind, Lexeme, Mode},
        lines::LineBreaks,
    },
};

impl Window {
    /// The same as [`Self::peek`], but a comment is a token too.
    pub(in crate::read) fn peek_written(
        &mut self,
        mode: Mode,
    ) -> Result<Option<Lexeme>, ReadError> {
        if self.front.is_some() {
            return Ok(self.front);
        }
        if self.seen == 0 && !self.skip_white_space() {
            return Ok(None);
        }
        if self.start < self.filled && self.buffer[self.start] == b'#' {
            self.scan_comment()
        } else {
            self.scan(mode)
        }
    }

    /// The line breaks before the token at the front.
    pub(in crate::read) const fn lines(&self) -> LineBreaks {
        self.lines
    }

    /// The same as [`Self::consume`], for a token of [`Self::peek_written`].
    pub(in crate::read) fn consume_written(&mut self, token: Lexeme) {
        self.consume(token);
        self.lines = LineBreaks::default();
        self.ahead = Ahead::default();
        if token.kind == Kind::Comment
            && self.start < self.filled
            && self.buffer[self.start] == b'\x0c'
        {
            self.start += 1;
        }
    }

    /// Consumes whitespace only. `false` if more input is needed.
    fn skip_white_space(&mut self) -> bool {
        if self.within == Within::Start && !self.skip_mark() {
            return false;
        }
        let live = &self.buffer[self.start..self.filled];
        let space = Self::space(live);
        self.lines.add(&live[..space]);
        self.after_dot &= space == 0;
        self.start += space;
        space < live.len() || self.ended
    }

    /// The comment at the front, once all of it is read.
    fn scan_comment(&mut self) -> Result<Option<Lexeme>, ReadError> {
        let live = &self.buffer[self.start..self.filled];
        let from = self.seen.max(1);
        let part = CommentPart::scan(&live[from..], self.ended);
        let length = from + part.text.len();
        if length > self.limit {
            return Err(ReadError::TokenLimit { limit: self.limit });
        }
        if !part.valid {
            self.start += length;
            return Err(ReadError::Syntax("UTF-8"));
        }
        if part.whole {
            self.seen = 0;
            self.front = Some(Lexeme {
                kind: Kind::Comment,
                length,
            });
        } else {
            self.seen = length;
        }
        Ok(self.front)
    }
}

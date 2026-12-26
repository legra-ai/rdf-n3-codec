//! The part of the input that is in memory.

use rdf_structural_model::DocumentPosition;

use super::{
    lexeme::{Kind, Lexeme, Mode},
    scan::{Scan, Scanner},
};
use crate::ReadError;

/// Buffered input: the front is the next token, the back is where reads go.
pub(super) struct Window {
    buffer: Vec<u8>,
    /// The first byte that is not consumed.
    start: usize,
    /// The end of the bytes read.
    filled: usize,
    /// Whether the input has ended.
    ended: bool,
    /// The place of the buffer's first byte.
    origin: DocumentPosition,
    /// Whether `start` is inside a comment.
    comment: bool,
    /// The token at `start`, if it is known.
    front: Option<Lexeme>,
    /// How much of an incomplete token is scanned.
    seen: usize,
    /// Whether the last byte consumed is a period that ended a statement.
    after_dot: bool,
    /// The longest token.
    limit: usize,
}

impl Window {
    pub(super) const DEFAULT_BYTES: usize = 2 << 10;
    pub(super) const MINIMUM_BYTES: usize = 512;
    /// What the scanner may look at after a token.
    const LOOKAHEAD: usize = 8;

    pub(super) fn new(limit: usize) -> Self {
        Self {
            buffer: vec![0; Self::DEFAULT_BYTES],
            start: 0,
            filled: 0,
            ended: false,
            origin: DocumentPosition::START,
            comment: false,
            front: None,
            seen: 0,
            after_dot: false,
            limit,
        }
    }

    /// Replaces the buffer, before the first read.
    pub(super) fn resize(&mut self, bytes: usize) {
        self.buffer = vec![0; bytes];
    }

    /// The place of the next token.
    pub(super) fn position(&self) -> DocumentPosition {
        self.origin.after(&self.buffer[..self.start])
    }

    /// The same, counted on from `known`, the place of an earlier token.
    pub(super) fn position_after(&self, known: DocumentPosition) -> DocumentPosition {
        let from = known.max(self.origin);
        let skipped = usize::try_from(from.byte_offset() - self.origin.byte_offset())
            .map_or(self.start, |bytes| bytes.min(self.start));
        from.after(&self.buffer[skipped..self.start])
    }

    /// The bytes of the token that [`Self::peek`] returned.
    pub(super) fn bytes(&self, token: Lexeme) -> &[u8] {
        &self.buffer[self.start..self.start + token.length]
    }

    pub(super) fn consume(&mut self, token: Lexeme) {
        self.start += token.length;
        self.front = None;
        self.after_dot = token.kind == Kind::Dot;
    }

    /// The next token, or `None` if more input is needed to know it.
    pub(super) fn peek(&mut self, mode: Mode) -> Result<Option<Lexeme>, ReadError> {
        if self.front.is_some() {
            return Ok(self.front);
        }
        if self.seen == 0 && !self.skip_space()? {
            return Ok(None);
        }
        let live = &self.buffer[self.start..self.filled];
        let Some(first) = live.first() else {
            return Ok(self.ended.then_some(Lexeme {
                kind: Kind::End,
                length: 0,
            }));
        };
        if self.after_dot && first.is_ascii_digit() {
            return Err(ReadError::Syntax("no digit right after the period"));
        }
        match Scanner::new(live, self.ended, mode, self.seen).scan() {
            Scan::Token(token) if token.length <= self.limit => {
                self.seen = 0;
                self.front = Some(token);
                Ok(self.front)
            }
            Scan::More { seen } if live.len() <= self.limit.saturating_add(Self::LOOKAHEAD) => {
                self.seen = seen;
                Ok(None)
            }
            Scan::Fail(error) => Err(error),
            _ => Err(ReadError::TokenLimit { limit: self.limit }),
        }
    }

    /// Consumes whitespace and comments. `false` if more input is needed.
    fn skip_space(&mut self) -> Result<bool, ReadError> {
        loop {
            if self.comment && !self.skip_comment()? {
                return Ok(false);
            }
            let live = &self.buffer[self.start..self.filled];
            if live.first().is_some_and(|byte| *byte > b'#') {
                return Ok(true);
            }
            let space = live
                .iter()
                .position(|byte| !matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
                .unwrap_or(live.len());
            self.after_dot &= space == 0;
            self.start += space;
            match live.get(space) {
                None => return Ok(self.ended),
                Some(b'#') => {
                    self.comment = true;
                    self.after_dot = false;
                    self.start += 1;
                }
                Some(_) => return Ok(true),
            }
        }
    }

    /// Consumes the rest of a comment as far as it is read. `false` if it may
    /// go on.
    fn skip_comment(&mut self) -> Result<bool, ReadError> {
        let live = &self.buffer[self.start..self.filled];
        let end = memchr::memchr3(b'\n', b'\r', b'\x0c', live);
        let text = &live[..end.unwrap_or(live.len())];
        let whole = end.is_some() || self.ended;
        let length = match std::str::from_utf8(text) {
            Ok(_) => text.len(),
            // The last character may go on in the input to come.
            Err(error) if !whole && error.error_len().is_none() => error.valid_up_to(),
            Err(error) => {
                self.start += error.valid_up_to();
                return Err(ReadError::Syntax("UTF-8"));
            }
        };
        self.start += length;
        self.comment = !whole;
        if end.is_some_and(|end| live[end] == b'\x0c') {
            self.start += 1;
        }
        Ok(whole)
    }

    /// Room for more input, never empty.
    pub(super) fn room(&mut self) -> &mut [u8] {
        if self.filled == self.buffer.len() {
            let live = self.filled - self.start;
            self.origin = self.position();
            self.buffer.copy_within(self.start..self.filled, 0);
            (self.start, self.filled) = (0, live);
            if live > self.buffer.len() / 2 {
                self.buffer.resize(self.buffer.len() * 2, 0);
            }
        }
        &mut self.buffer[self.filled..]
    }

    /// Accounts for `count` bytes read into [`Self::room`]; none is the end.
    pub(super) const fn filled(&mut self, count: usize) {
        self.filled += count;
        self.ended = count == 0;
    }
}

//! The part of the input that is in memory.

use rdf_structural_model::DocumentPosition;

use super::{ahead::Ahead, unfinished::Unfinished};
use crate::{
    ReadError,
    read::{
        comments::Comments,
        lexeme::{Kind, Lexeme, Mode},
        lines::LineBreaks,
        scan::{Scan, Scanner},
    },
};

/// What `start` is in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Within {
    /// The start of the document, where a byte order mark may stand.
    Start,
    /// A token or the space between tokens.
    Text,
    /// The same, for a caller that keeps comments. It is a state of its own to
    /// cost others nothing.
    KeptText,
    Comment,
}

/// Buffered input: the front is the next token, the back is where reads go.
pub(in crate::read) struct Window {
    pub(super) buffer: Vec<u8>,
    /// The first byte that is not consumed.
    pub(super) start: usize,
    /// The end of the bytes read.
    pub(super) filled: usize,
    /// Whether the input has ended.
    pub(super) ended: bool,
    /// The place of the buffer's first byte.
    origin: DocumentPosition,
    pub(super) within: Within,
    /// The comments, if the caller wants them.
    pub(super) comments: Option<Box<Comments>>,
    /// The token at `start`, if it is known.
    pub(super) front: Option<Lexeme>,
    /// How much of an incomplete token is scanned.
    pub(super) seen: usize,
    /// The same, for a token that is scanned from its start again.
    unfinished: Option<Unfinished>,
    /// Whether the last byte consumed is a period that ended a statement.
    pub(super) after_dot: bool,
    /// The longest token.
    pub(super) limit: usize,
    /// The line breaks since the last token, if the caller takes tokens.
    pub(super) lines: LineBreaks,
    /// What is known of the input after the front token, likewise.
    pub(super) ahead: Ahead,
}

impl Window {
    pub(in crate::read) const DEFAULT_BYTES: usize = 2 << 10;
    pub(in crate::read) const MINIMUM_BYTES: usize = 512;
    /// What the scanner may look at after a token.
    pub(super) const LOOKAHEAD: usize = 8;

    pub(in crate::read) fn new(limit: usize) -> Self {
        Self {
            buffer: vec![0; Self::DEFAULT_BYTES],
            start: 0,
            filled: 0,
            ended: false,
            origin: DocumentPosition::START,
            within: Within::Start,
            comments: None,
            front: None,
            seen: 0,
            unfinished: None,
            after_dot: false,
            limit,
            lines: LineBreaks::default(),
            ahead: Ahead::default(),
        }
    }

    /// Replaces the buffer, before the first read.
    pub(in crate::read) fn resize(&mut self, bytes: usize) {
        self.buffer = vec![0; bytes];
    }

    /// Keeps comments from now on.
    pub(in crate::read) fn keep_comments(&mut self, comments: Comments) {
        self.comments = Some(Box::new(comments));
    }

    pub(in crate::read) fn comments_mut(&mut self) -> Option<&mut Comments> {
        self.comments.as_deref_mut()
    }

    /// The place of the next token.
    pub(in crate::read) fn position(&self) -> DocumentPosition {
        self.origin.after(&self.buffer[..self.start])
    }

    /// The same, counted on from `known`, the place of an earlier token.
    pub(in crate::read) fn position_after(&self, known: DocumentPosition) -> DocumentPosition {
        let from = known.max(self.origin);
        let skipped = usize::try_from(from.byte_offset() - self.origin.byte_offset())
            .map_or(self.start, |bytes| bytes.min(self.start));
        from.after(&self.buffer[skipped..self.start])
    }

    /// The bytes of the token that [`Self::peek`] returned.
    pub(in crate::read) fn bytes(&self, token: Lexeme) -> &[u8] {
        &self.buffer[self.start..self.start + token.length]
    }

    pub(in crate::read) fn consume(&mut self, token: Lexeme) {
        self.start += token.length;
        self.front = None;
        self.after_dot = token.kind == Kind::Dot;
    }

    /// The next token, or `None` if more input is needed to know it.
    pub(in crate::read) fn peek(&mut self, mode: Mode) -> Result<Option<Lexeme>, ReadError> {
        if self.front.is_some() {
            return Ok(self.front);
        }
        if self.seen == 0 && !self.skip_space()? {
            return Ok(None);
        }
        self.scan(mode)
    }

    /// The token at the front, where neither whitespace nor a comment is.
    #[inline(always)]
    pub(super) fn scan(&mut self, mode: Mode) -> Result<Option<Lexeme>, ReadError> {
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
        if !self.ended
            && live.len() <= self.limit
            && !Unfinished::is_worth_scanning(&mut self.unfinished, live)
        {
            return Ok(None);
        }
        self.unfinished = None;
        match Scanner::new(live, self.ended, mode, self.seen).scan() {
            Scan::Token(token) if token.length <= self.limit => {
                self.seen = 0;
                self.front = Some(token);
                Ok(self.front)
            }
            Scan::More { seen } if live.len() <= self.limit.saturating_add(Self::LOOKAHEAD) => {
                self.seen = seen;
                if seen == 0 {
                    self.unfinished = Some(Unfinished::new(live));
                }
                Ok(None)
            }
            Scan::Fail(error) => Err(error),
            _ => Err(ReadError::TokenLimit { limit: self.limit }),
        }
    }

    /// Room for more input, never empty.
    pub(in crate::read) fn room(&mut self) -> &mut [u8] {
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
    pub(in crate::read) const fn filled(&mut self, count: usize) {
        self.filled += count;
        self.ended = count == 0;
    }
}

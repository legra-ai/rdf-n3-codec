//! The part of the input that is in memory.

use rdf_structural_model::DocumentPosition;
use rdf_winnow::ByteOrderMark;

use super::{
    comments::Comments,
    lexeme::{Kind, Lexeme, Mode},
    scan::{Scan, Scanner},
};
use crate::ReadError;

/// What `start` is in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Within {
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
    within: Within,
    /// The comments, if the caller wants them.
    comments: Option<Box<Comments>>,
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
            within: Within::Start,
            comments: None,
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

    /// Keeps comments from now on.
    pub(super) fn keep_comments(&mut self, comments: Comments) {
        self.comments = Some(Box::new(comments));
    }

    pub(super) fn comments_mut(&mut self) -> Option<&mut Comments> {
        self.comments.as_deref_mut()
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
            if self.within != Within::Text && !self.resume()? {
                return Ok(false);
            }
            let live = &self.buffer[self.start..self.filled];
            if live.first().is_some_and(|byte| *byte > b'#') {
                return Ok(true);
            }
            let space = Self::space(live);
            self.after_dot &= space == 0;
            self.start += space;
            match live.get(space) {
                None => return Ok(self.ended),
                Some(b'#') => self.start_comment()?,
                Some(_) => return Ok(true),
            }
        }
    }

    /// How many bytes at the front are whitespace.
    fn space(live: &[u8]) -> usize {
        live.iter()
            .position(|byte| !matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
            .unwrap_or(live.len())
    }

    /// Goes on in the middle of what stands before a token. `false` if more
    /// input is needed.
    fn resume(&mut self) -> Result<bool, ReadError> {
        if self.within == Within::Start && !self.skip_mark()
            || self.within == Within::Comment && !self.skip_comment()?
        {
            return Ok(false);
        }
        match self.within {
            Within::KeptText => self.skip_kept_space(),
            _ => Ok(true),
        }
    }

    /// The same as [`Self::skip_space`], for a caller that keeps comments.
    fn skip_kept_space(&mut self) -> Result<bool, ReadError> {
        loop {
            let live = &self.buffer[self.start..self.filled];
            let space = Self::space(live);
            let next = live.get(space).copied();
            if let Some(comments) = &mut self.comments {
                comments.space(&live[..space]);
                if next.map_or(self.ended, |byte| byte != b'#') {
                    comments.token();
                }
            }
            self.after_dot &= space == 0;
            self.start += space;
            match next {
                None => return Ok(self.ended),
                Some(b'#') => {
                    self.start_comment()?;
                    if !self.skip_comment()? {
                        return Ok(false);
                    }
                }
                Some(_) => return Ok(true),
            }
        }
    }

    /// Tokens and the space between them follow.
    const fn enter_text(&mut self) {
        self.within = if self.comments.is_some() {
            Within::KeptText
        } else {
            Within::Text
        };
    }

    /// Consumes a byte order mark. `false` if more input is needed.
    fn skip_mark(&mut self) -> bool {
        let live = &self.buffer[self.start..self.filled];
        let Some(length) = ByteOrderMark::skip(live, self.ended) else {
            return false;
        };
        self.start += length;
        self.enter_text();
        true
    }

    /// Consumes the `#` of a comment.
    fn start_comment(&mut self) -> Result<(), ReadError> {
        if let Some(known) = self.comments.as_ref().map(|comments| comments.place) {
            let position = self.position_after(known);
            if let Some(comments) = &mut self.comments {
                comments.start(position)?;
            }
        }
        self.within = Within::Comment;
        self.after_dot = false;
        self.start += 1;
        Ok(())
    }

    /// Consumes the rest of a comment as far as it is read. `false` if it may
    /// go on.
    fn skip_comment(&mut self) -> Result<bool, ReadError> {
        let live = &self.buffer[self.start..self.filled];
        let end = memchr::memchr3(b'\n', b'\r', b'\x0c', live);
        let bytes = &live[..end.unwrap_or(live.len())];
        let whole = end.is_some() || self.ended;
        let (text, valid) = match std::str::from_utf8(bytes) {
            Ok(text) => (text, true),
            // The last character may go on in the input to come.
            Err(error) => (
                std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or_default(),
                !whole && error.error_len().is_none(),
            ),
        };
        if let Some(comments) = &mut self.comments
            && let Err(allowed) = comments.text(text)
        {
            self.start += allowed;
            return Err(comments.exceeded());
        }
        // A form feed belongs to the comment that it ends.
        let form_feed = end.is_some_and(|end| live[end] == b'\x0c');
        self.start += text.len();
        if !valid {
            return Err(ReadError::Syntax("UTF-8"));
        }
        self.start += usize::from(form_feed);
        if whole {
            self.enter_text();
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

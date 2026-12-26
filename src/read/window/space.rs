//! What stands between tokens.

use rdf_winnow::ByteOrderMark;

use super::window::{Window, Within};
use crate::ReadError;

/// The rest of a comment as far as it is read.
pub(super) struct CommentPart<'a> {
    pub(super) text: &'a str,
    /// Whether all is UTF-8. If not, `text` ends where it stops to be.
    pub(super) valid: bool,
    /// Whether the comment ends after `text`.
    pub(super) whole: bool,
    /// Whether a form feed ends it, which belongs to the comment.
    pub(super) form_feed: bool,
}

impl<'a> CommentPart<'a> {
    pub(super) fn scan(live: &'a [u8], ended: bool) -> Self {
        let end = memchr::memchr3(b'\n', b'\r', b'\x0c', live);
        let bytes = &live[..end.unwrap_or(live.len())];
        let whole = end.is_some() || ended;
        let (text, valid) = match std::str::from_utf8(bytes) {
            Ok(text) => (text, true),
            // The last character may go on in the input to come.
            Err(error) => (
                std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or_default(),
                !whole && error.error_len().is_none(),
            ),
        };
        Self {
            text,
            valid,
            whole,
            form_feed: end.is_some_and(|end| live[end] == b'\x0c'),
        }
    }
}

impl Window {
    /// Consumes whitespace and comments. `false` if more input is needed.
    pub(super) fn skip_space(&mut self) -> Result<bool, ReadError> {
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
    pub(super) fn space(live: &[u8]) -> usize {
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
    pub(super) fn skip_mark(&mut self) -> bool {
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
        let part = CommentPart::scan(live, self.ended);
        if let Some(comments) = &mut self.comments
            && let Err(allowed) = comments.text(part.text)
        {
            self.start += allowed;
            return Err(comments.exceeded());
        }
        self.start += part.text.len();
        if !part.valid {
            return Err(ReadError::Syntax("UTF-8"));
        }
        let CommentPart {
            whole, form_feed, ..
        } = part;
        self.start += usize::from(form_feed);
        if whole {
            self.enter_text();
        }
        Ok(whole)
    }
}

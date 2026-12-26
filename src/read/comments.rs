//! Comments, for a caller that keeps them.

use std::num::NonZeroUsize;

use rdf_structural_model::DocumentPosition;

use super::lines::LineBreaks;
use crate::ReadError;

/// A comment in a document.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Comment {
    text: String,
    position: DocumentPosition,
    is_beside: bool,
    is_detached: bool,
}

impl Comment {
    /// All between the `#` and the end of the line, white space included.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The same, owned.
    #[must_use]
    pub fn into_text(self) -> String {
        self.text
    }

    /// The place of the `#`.
    #[must_use]
    pub const fn position(&self) -> DocumentPosition {
        self.position
    }

    /// Whether a token, or the end of one, comes before it on its line. Other
    /// comments have a line of their own, above what follows.
    #[must_use]
    pub const fn is_beside(&self) -> bool {
        self.is_beside
    }

    /// Whether an empty line follows. It may hold white space.
    #[must_use]
    pub const fn is_detached(&self) -> bool {
        self.is_detached
    }
}

/// The comments that were read and not taken yet.
#[derive(Debug)]
pub(super) struct Comments {
    // bounded: by `limit` bytes, as is `last`.
    read: Vec<Comment>,
    /// The comment read last, until the token after it shows whether it is
    /// detached.
    last: Option<Comment>,
    /// The bytes of `read` and `last`.
    bytes: usize,
    limit: usize,
    /// The place of the comment read last. Lines are counted on from here.
    pub(super) place: DocumentPosition,
    lines: LineBreaks,
    /// Whether a token stands on this line.
    beside: bool,
}

impl Comments {
    pub(super) fn new(limit: NonZeroUsize) -> Self {
        Self {
            read: Vec::new(),
            last: None,
            bytes: 0,
            limit: limit.get(),
            place: DocumentPosition::START,
            lines: LineBreaks::default(),
            beside: false,
        }
    }

    pub(super) fn space(&mut self, space: &[u8]) {
        self.lines.add(space);
        self.beside &= !self.lines.any();
    }

    /// A token follows, or the end of the document.
    pub(super) fn token(&mut self) {
        self.settle();
        self.beside = true;
    }

    /// A comment starts at `position`.
    pub(super) fn start(&mut self, position: DocumentPosition) -> Result<(), ReadError> {
        self.settle();
        self.count(size_of::<Comment>())
            .map_err(|_| self.exceeded())?;
        self.place = position;
        self.last = Some(Comment {
            text: String::new(),
            position,
            is_beside: self.beside,
            is_detached: false,
        });
        Ok(())
    }

    /// More of the comment. The error has the number of bytes of `text` that
    /// the limit allows.
    pub(super) fn text(&mut self, text: &str) -> Result<(), usize> {
        self.count(text.len())?;
        if let Some(last) = &mut self.last {
            last.text.push_str(text);
        }
        Ok(())
    }

    pub(super) const fn exceeded(&self) -> ReadError {
        ReadError::CommentLimit { limit: self.limit }
    }

    pub(super) fn take(&mut self) -> Vec<Comment> {
        // The text of `last` still counts.
        self.bytes = self
            .last
            .as_ref()
            .map_or(0, |last| size_of::<Comment>() + last.text.len());
        std::mem::take(&mut self.read)
    }

    fn settle(&mut self) {
        if let Some(mut last) = self.last.take() {
            last.is_detached = self.lines.empty_line();
            self.read.push(last);
        }
        self.lines = LineBreaks::default();
    }

    fn count(&mut self, bytes: usize) -> Result<(), usize> {
        let left = self.limit - self.bytes;
        if bytes > left {
            return Err(left);
        }
        self.bytes += bytes;
        Ok(())
    }
}

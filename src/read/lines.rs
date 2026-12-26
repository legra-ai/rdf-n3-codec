//! Line breaks between tokens.

/// Counts the line breaks since the last token or comment.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct LineBreaks {
    count: usize,
    /// Whether the last byte was a carriage return, which makes one line break
    /// with a line feed.
    after_return: bool,
}

impl LineBreaks {
    pub(super) fn add(&mut self, space: &[u8]) {
        for &byte in space {
            self.count += usize::from(byte == b'\r' || byte == b'\n' && !self.after_return);
            self.after_return = byte == b'\r';
        }
    }

    /// Whether another line has started.
    pub(super) const fn any(self) -> bool {
        self.count > 0
    }

    /// Whether at least one line was empty.
    pub(super) const fn empty_line(self) -> bool {
        self.count > 1
    }
}

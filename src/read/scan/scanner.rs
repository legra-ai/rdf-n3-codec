//! The choice of a rule by the first byte.

use crate::{
    ReadError,
    read::lexeme::{Kind, Lexeme, Mode},
};

/// What the buffered bytes start with.
#[derive(Debug)]
pub(in crate::read) enum Scan {
    /// A whole token.
    Token(Lexeme),
    /// A token that may go on after the buffered bytes. The next scan of the
    /// same token need not look at its first `seen` bytes again.
    More { seen: usize },
    /// No token.
    Fail(ReadError),
}

impl Scan {
    pub(super) const fn token(kind: Kind, length: usize) -> Self {
        Self::Token(Lexeme { kind, length })
    }

    pub(super) const fn expected(what: &'static str) -> Self {
        Self::Fail(ReadError::Syntax(what))
    }
}

/// The buffered bytes from the start of a token.
#[derive(Clone, Copy)]
pub(in crate::read) struct Scanner<'a> {
    pub(super) bytes: &'a [u8],
    /// Whether the input ends after the bytes.
    pub(super) end: bool,
    pub(super) mode: Mode,
    /// How much of the token an earlier scan has seen.
    pub(super) seen: usize,
}

impl<'a> Scanner<'a> {
    /// `bytes` is not empty, and starts with neither whitespace nor a comment.
    pub(in crate::read) const fn new(bytes: &'a [u8], end: bool, mode: Mode, seen: usize) -> Self {
        Self {
            bytes,
            end,
            mode,
            seen,
        }
    }

    pub(in crate::read) fn scan(self) -> Scan {
        match self.bytes[0] {
            b'<' => self.angle(),
            b'"' | b'\'' => self.quoted(),
            b':' => self.local_name(0),
            b'_' => self.blank(),
            b'?' => self.quick_variable(),
            b'@' if self.mode.tagged => self.language(),
            b'@' => self.at_word(),
            b'0'..=b'9' | b'+' | b'-' => self.number(),
            b'.' => self.dot(),
            b'=' => self.pair(b'>', Kind::Implies, Kind::Equals),
            b'^' => self.pair(b'^', Kind::Datatype, Kind::Backward),
            b'{' => self.pair(b'|', Kind::OpenAnnotation, Kind::OpenFormula),
            b')' => self.close_parenthesis(),
            b'>' => self.only_pair(b'>', Kind::CloseReified, "'>>'"),
            b'|' => self.only_pair(b'}', Kind::CloseAnnotation, "'|}'"),
            byte if byte.is_ascii_alphabetic() || !byte.is_ascii() => self.word_or_name(),
            byte => Self::symbol(byte),
        }
    }

    /// The byte at `at`. `None` in the middle of the input means that the scan
    /// must wait; use [`Self::wait`] then.
    pub(super) fn byte(&self, at: usize) -> Option<u8> {
        self.bytes.get(at).copied()
    }

    /// Whether the byte at `at` is still to come.
    pub(super) fn awaits(&self, at: usize) -> bool {
        at >= self.bytes.len() && !self.end
    }

    pub(super) const MORE: Scan = Scan::More { seen: 0 };
}

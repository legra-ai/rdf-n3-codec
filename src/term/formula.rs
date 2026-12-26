//! Identity of formulas.

use std::fmt;

/// A formula of one document: the document itself or a `{ … }` in it.
///
/// Numbers follow the order of the opening braces, and are unique within a
/// document only.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct FormulaId(u64);

impl FormulaId {
    /// The document, the outermost formula.
    pub const DOCUMENT: Self = Self(0);

    /// The formula with this number, for a document that the caller writes.
    #[must_use]
    pub const fn new(number: u64) -> Self {
        Self(number)
    }

    /// The formula's number; the document has 0.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    /// Whether this is the document itself.
    #[must_use]
    pub const fn is_document(self) -> bool {
        self.0 == 0
    }

    /// The formula that opens after this one. Each takes a byte of input, so
    /// the numbers do not run out.
    pub(crate) const fn next(self) -> Self {
        Self(self.0 + 1)
    }
}

impl fmt::Display for FormulaId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{{}}}", self.0)
    }
}

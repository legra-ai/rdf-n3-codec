//! The number of a statement in its document.

/// Which statement of the document an item came from, counted from zero.
///
/// Only the statements directly in the document count. All that is written in
/// one has its ordinal: property lists, lists, paths, reified triples and
/// annotations, and also formulas with all that they contain. Directives do
/// not count. A statement without items, such as `:a .`, does, so ordinals can
/// have gaps.
///
/// Once the ordinal has changed, no later item has a formula of an earlier
/// statement, or a blank node without a label from one. A program that keeps
/// something for them can then let it go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StatementOrdinal(u64);

impl StatementOrdinal {
    pub(crate) const fn new(index: u64) -> Self {
        Self(index)
    }

    /// The ordinal as a number; the first statement has 0.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

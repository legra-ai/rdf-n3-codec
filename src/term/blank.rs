//! Borrowed blank nodes.

use rdf_structural_model::BlankNodeOrigin;

use super::FormulaId;

/// A borrowed blank node.
///
/// A label counts within one formula: `_:x` in two formulas is two nodes, so
/// the formula is part of the node's identity.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct BlankNodeView<'a> {
    formula: FormulaId,
    label: &'a str,
}

impl<'a> BlankNodeView<'a> {
    /// What the labels of nodes without one start with. No document can write
    /// a label with `[`, so they never meet a label of the document.
    pub(crate) const ANONYMOUS: &'static str = "[]";

    /// The node with `label`, without `_:`, in `formula`.
    #[must_use]
    pub const fn new(formula: FormulaId, label: &'a str) -> Self {
        Self { formula, label }
    }

    /// The formula the node belongs to.
    #[must_use]
    pub const fn formula(self) -> FormulaId {
        self.formula
    }

    /// The document's label without `_:`, or a generated one for a node that
    /// has none.
    #[must_use]
    pub const fn label(self) -> &'a str {
        self.label
    }

    /// The number of a node that has no label. Each is there once in a
    /// document, also if it has formulas.
    pub(crate) fn number(self) -> Option<u64> {
        self.label.strip_prefix(Self::ANONYMOUS)?.parse().ok()
    }

    /// Whether the document labelled the node, or implied it by `[ ]`, a list
    /// or a path.
    #[must_use]
    pub fn origin(self) -> BlankNodeOrigin {
        if self.label.starts_with(Self::ANONYMOUS) {
            BlankNodeOrigin::Anonymous
        } else {
            BlankNodeOrigin::Labelled
        }
    }
}

//! Terms that are written out at the place of their use.

use super::rope::Rope;
use crate::term::{FormulaId, Term};

/// A term without a name to refer to, so that it can be written only once.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Inline {
    Formula(FormulaId),
    /// A list, by the label of its first node.
    List(Box<str>),
}

impl Inline {
    pub(super) fn is(&self, term: &Term<'_>) -> bool {
        match (self, term) {
            (Self::Formula(id), Term::Formula(formula)) => id == formula,
            (Self::List(head), Term::BlankNode(node)) => **head == *node.label(),
            _ => false,
        }
    }
}

/// What an unfinished list expects.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Links {
    /// The member at this node.
    First(Box<str>),
    /// What follows this node.
    Rest(Box<str>),
    /// Nothing: the list, or the formula, is complete.
    Complete,
}

/// The text of such a term, until a statement uses it.
#[derive(Debug)]
pub(super) struct Fragment {
    pub(super) term: Inline,
    pub(super) links: Links,
    pub(super) text: Rope,
}

impl Fragment {
    pub(super) const fn complete(term: Inline, text: Rope) -> Self {
        Self {
            term,
            links: Links::Complete,
            text,
        }
    }

    pub(super) fn is_complete(&self) -> bool {
        self.links == Links::Complete
    }
}

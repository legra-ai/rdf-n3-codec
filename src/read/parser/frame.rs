//! Open formulas, property lists and lists.

use crate::term::FormulaId;

/// Which part of a statement or list the expression in progress is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Role {
    Subject,
    Predicate,
    /// The predicate after `is`, which `of` ends.
    PredicateOf,
    Object,
    Member,
}

/// Which way a path goes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Direction {
    /// `!`: to the object.
    Forward,
    /// `^`: to the subject.
    Backward,
}

/// How many members of a list are complete.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Members {
    None,
    One,
    /// More than one: the current node is above the head on the stack.
    Many,
}

/// What the statements of a property list are about.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Subject {
    /// A new blank node.
    Blank,
    /// The IRI after `id`.
    Iri,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Structure {
    /// A formula, and the one around it.
    Formula {
        parent: FormulaId,
    },
    /// The document.
    Document,
    PropertyList(Subject),
    List(Members),
}

/// An open structure and the expression in progress directly inside it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    pub(super) structure: Structure,
    /// Where its terms begin on the stack: the subject, then the predicate and
    /// the object, or the nodes of a list.
    pub(super) base: usize,
    pub(super) role: Role,
    /// The path step that the next item completes.
    pub(super) path: Option<Direction>,
    /// Whether the predicate runs from object to subject.
    pub(super) reversed: bool,
}

impl Frame {
    pub(super) const fn new(structure: Structure, base: usize) -> Self {
        Self {
            structure,
            base,
            role: match structure {
                Structure::List(_) => Role::Member,
                _ => Role::Subject,
            },
            path: None,
            reversed: false,
        }
    }
}

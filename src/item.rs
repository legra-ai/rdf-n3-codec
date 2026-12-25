//! What a pull returns.

use crate::term::{FormulaId, Term, VariableView};

/// Why a statement exists.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum StatementOrigin {
    /// The document writes it: a verb with its subject and object.
    Written,
    /// A list `( … )` implies it, as `rdf:first` or `rdf:rest`.
    List,
    /// A path `:a!:b` or `:a^:b` implies it.
    Path,
}

/// One statement and the formula it belongs to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Statement<'a> {
    /// The subject.
    pub subject: Term<'a>,
    /// The predicate.
    pub predicate: Term<'a>,
    /// The object.
    pub object: Term<'a>,
    /// The formula that contains the statement.
    pub formula: FormulaId,
    /// Why the statement exists.
    pub origin: StatementOrigin,
}

/// A name that `@forAll` or `@forSome` declares.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Quantifier<'a> {
    /// The variable; its scope is the formula with the declaration.
    pub variable: VariableView<'a>,
}

/// One item of a document, borrowed from the reader until the next pull.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Item<'a> {
    /// A formula opens. Its statements follow, up to its [`Item::FormulaEnd`].
    FormulaStart {
        /// The new formula.
        formula: FormulaId,
        /// The formula it is written in.
        parent: FormulaId,
    },
    /// A statement.
    Statement(Statement<'a>),
    /// A formula is complete: no statement of it follows.
    FormulaEnd {
        /// The formula.
        formula: FormulaId,
    },
    /// A quantified name is declared.
    Quantifier(Quantifier<'a>),
}

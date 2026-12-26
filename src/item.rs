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
    /// A reified triple `<< … >>`, or a reifier `~ :r` or an annotation
    /// `{| … |}` of a statement implies it, as `rdf:reifies`.
    Reification,
}

/// How the document writes a statement.
///
/// It says nothing about what the statement means. A writer uses it to put a
/// formula or a list, which has no name to refer to, where it was.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct StatementForm {
    /// The object comes first: `o is p of s` or `o <- p s`.
    pub inverse: bool,
    /// The statement stands in a property list `[ … ]` or an annotation
    /// `{| … |}`, not on its own.
    pub nested: bool,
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
    /// How the document writes it.
    pub form: StatementForm,
}

impl<'a> Statement<'a> {
    /// A statement of the document itself, written as subject, predicate and
    /// object.
    #[must_use]
    pub const fn new(subject: Term<'a>, predicate: Term<'a>, object: Term<'a>) -> Self {
        Self {
            subject,
            predicate,
            object,
            formula: FormulaId::DOCUMENT,
            origin: StatementOrigin::Written,
            form: StatementForm {
                inverse: false,
                nested: false,
            },
        }
    }

    /// The same in `formula`.
    #[must_use]
    pub const fn in_formula(mut self, formula: FormulaId) -> Self {
        self.formula = formula;
        self
    }

    /// The same as a link of a list: see [`N3Writer`](crate::N3Writer).
    #[must_use]
    pub const fn in_list(mut self) -> Self {
        self.origin = StatementOrigin::List;
        self
    }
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

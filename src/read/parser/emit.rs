//! Items to hand out, as places on the stack of terms.

use crate::{
    item::{Item, Quantifier, Statement, StatementForm, StatementOrigin},
    read::{
        terms::Terms,
        triples::{HeldTriple, TriplePlace},
    },
    term::{FormulaId, Term},
    vocabulary::Vocabulary,
};

/// A term of a statement.
#[derive(Clone, Copy, Debug)]
pub(in crate::read) enum Place {
    Stack(usize),
    Vocabulary(Vocabulary),
    /// The triple of a statement, as [`TriplePlace::Statement`].
    Triple {
        base: usize,
        reversed: bool,
    },
}

impl Place {
    fn term(self, terms: &Terms) -> Term<'_> {
        match self {
            Self::Stack(index) => terms.get(index),
            Self::Vocabulary(iri) => Term::Iri(terms.vocabulary(iri)),
            Self::Triple { base, reversed } => {
                let place = TriplePlace::Statement { base, reversed };
                Term::Triple(HeldTriple::view(terms, place))
            }
        }
    }
}

/// What becomes of the stack once the item is no longer lent.
#[derive(Clone, Copy, Debug)]
pub(super) enum After {
    Keep,
    /// Keep this many terms.
    Truncate(usize),
    /// Move the top term here and drop those between.
    Collapse(usize),
}

impl After {
    #[inline(always)]
    pub(super) fn apply(self, terms: &mut Terms) {
        match self {
            Self::Keep => {}
            Self::Truncate(count) => terms.truncate(count),
            Self::Collapse(index) => terms.collapse(index),
        }
    }
}

/// An item that the parser found.
#[derive(Clone, Copy, Debug)]
pub(in crate::read) enum Emit {
    FormulaStart {
        formula: FormulaId,
        parent: FormulaId,
    },
    FormulaEnd {
        formula: FormulaId,
    },
    /// The variable is on top of the stack, at this place.
    Quantifier(usize),
    Statement {
        terms: [Place; 3],
        formula: FormulaId,
        origin: StatementOrigin,
        form: StatementForm,
    },
}

impl Emit {
    pub(super) fn lend(self, terms: &Terms) -> Option<Item<'_>> {
        Some(match self {
            Self::FormulaStart { formula, parent } => Item::FormulaStart { formula, parent },
            Self::FormulaEnd { formula } => Item::FormulaEnd { formula },
            Self::Quantifier(index) => match terms.get(index) {
                Term::Variable(variable) => Item::Quantifier(Quantifier { variable }),
                _ => return None,
            },
            Self::Statement {
                terms: [subject, predicate, object],
                formula,
                origin,
                form,
            } => Item::Statement(Statement {
                subject: subject.term(terms),
                predicate: predicate.term(terms),
                object: object.term(terms),
                formula,
                origin,
                form,
            }),
        })
    }
}

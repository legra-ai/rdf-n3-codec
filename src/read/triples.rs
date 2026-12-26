//! Triple terms on the stack of terms.

use super::terms::Terms;
use crate::term::{Term, TripleView};

/// Where the three terms of a triple are.
#[derive(Clone, Copy, Debug)]
pub(super) enum TriplePlace {
    /// On the stack, from this place on, as a statement has them. They are
    /// `reversed` if the object comes first.
    Statement { base: usize, reversed: bool },
    /// Among the parts of triple terms, from this place on.
    Parts(usize),
}

/// A triple term that a reader lends.
#[derive(Clone, Copy)]
pub(crate) struct HeldTriple<'a> {
    terms: &'a Terms,
    place: TriplePlace,
}

impl<'a> HeldTriple<'a> {
    pub(super) const fn view(terms: &'a Terms, place: TriplePlace) -> TripleView<'a> {
        TripleView::held(Self { terms, place })
    }

    /// The subject, the predicate or the object.
    pub(crate) fn term(self, index: usize) -> Term<'a> {
        match self.place {
            TriplePlace::Statement { base, reversed } => {
                let index = if reversed { 2 - index } else { index };
                self.terms.get(base + index)
            }
            TriplePlace::Parts(first) => self.terms.part(first + index),
        }
    }
}

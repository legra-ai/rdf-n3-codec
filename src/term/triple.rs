//! Borrowed triple terms.

use std::{
    fmt,
    hash::{Hash, Hasher},
};

use super::Term;
use crate::read::HeldTriple;

/// A borrowed RDF 1.2 triple term, `<<( :s :p :o )>>`: a triple as a term. It
/// states nothing.
///
/// Its terms can be triple terms again. A reader accepts them up to
/// [`Self::DEEPEST`] levels, so going through them by recursion is safe.
#[derive(Clone, Copy)]
pub struct TripleView<'a>(Parts<'a>);

#[derive(Clone, Copy)]
enum Parts<'a> {
    /// The caller's.
    Made(&'a [Term<'a>; 3]),
    /// Those that a reader holds.
    Held(HeldTriple<'a>),
}

impl<'a> TripleView<'a> {
    /// How deep triple terms may stand in one another: this many fit any
    /// stack.
    pub const DEEPEST: usize = 128;

    /// The triple of a subject, a predicate and an object.
    #[must_use]
    pub const fn new(terms: &'a [Term<'a>; 3]) -> Self {
        Self(Parts::Made(terms))
    }

    pub(crate) const fn held(triple: HeldTriple<'a>) -> Self {
        Self(Parts::Held(triple))
    }

    /// The subject.
    #[must_use]
    pub fn subject(self) -> Term<'a> {
        self.term(0)
    }

    /// The predicate.
    #[must_use]
    pub fn predicate(self) -> Term<'a> {
        self.term(1)
    }

    /// The object.
    #[must_use]
    pub fn object(self) -> Term<'a> {
        self.term(2)
    }

    /// The subject, the predicate and the object.
    #[must_use]
    pub fn terms(self) -> [Term<'a>; 3] {
        [self.subject(), self.predicate(), self.object()]
    }

    fn term(self, index: usize) -> Term<'a> {
        match self.0 {
            Parts::Made(terms) => terms[index],
            Parts::Held(triple) => triple.term(index),
        }
    }
}

impl PartialEq for TripleView<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.terms() == other.terms()
    }
}

impl Eq for TripleView<'_> {}

impl Hash for TripleView<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.terms().hash(state);
    }
}

impl fmt::Debug for TripleView<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("TripleView").field(&self.terms()).finish()
    }
}

impl fmt::Display for TripleView<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [subject, predicate, object] = self.terms();
        write!(f, "<<( {subject} {predicate} {object} )>>")
    }
}

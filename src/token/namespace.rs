//! What prefixes stand for.

use crate::term::IriView;

/// What a prefix stands for at some place in a document.
///
/// Two are equal if names with them and the same local part are the same IRI.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Namespace<'a> {
    /// The full IRI.
    Absolute(IriView<'a>),
    /// A relative reference, where the document does not say its base. Only a
    /// reader with [`RelativeIris::Kept`](crate::RelativeIris::Kept) gives it.
    Relative(RelativeNamespace<'a>),
}

/// A relative reference to an unknown base.
///
/// A document may declare a base that is itself relative, such as
/// `@base <data/> .`. The same reference before and after that is not the same
/// IRI, so two are equal only if as many such declarations precede both.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct RelativeNamespace<'a> {
    pub(crate) reference: &'a str,
    pub(crate) bases: u64,
}

impl<'a> Namespace<'a> {
    /// The IRI or the reference, with its escapes decoded.
    #[must_use]
    pub fn as_str(self) -> &'a str {
        match self {
            Self::Absolute(iri) => iri.as_str(),
            Self::Relative(relative) => relative.reference,
        }
    }

    /// The same without its kind: see [`TokenKind`](super::TokenKind).
    pub(crate) fn view(self) -> IriView<'a> {
        match self {
            Self::Absolute(iri) => iri,
            Self::Relative(relative) => IriView::new_unchecked(relative.reference),
        }
    }
}

impl<'a> RelativeNamespace<'a> {
    /// The reference, with its escapes decoded.
    #[must_use]
    pub const fn reference(self) -> &'a str {
        self.reference
    }

    /// How many relative bases the document declared before.
    #[must_use]
    pub const fn bases(self) -> u64 {
        self.bases
    }
}

//! Borrowed IRIs.

use std::{
    cmp::Ordering,
    hash::{Hash, Hasher},
};

use iri_rfc3987::Iri;

/// A borrowed absolute IRI, which the reader has validated.
///
/// Two are equal if their texts are.
#[derive(Clone, Copy, Debug)]
pub struct IriView<'a>(Source<'a>);

/// The parsed IRI: owning it need not parse it again.
#[derive(Clone, Copy, Debug)]
enum Source<'a> {
    Document(&'a Iri<String>),
    Vocabulary(&'a Iri<&'static str>),
}

impl<'a> IriView<'a> {
    pub(crate) const fn document(iri: &'a Iri<String>) -> Self {
        Self(Source::Document(iri))
    }

    pub(crate) const fn vocabulary(iri: &'a Iri<&'static str>) -> Self {
        Self(Source::Vocabulary(iri))
    }

    /// The IRI's text.
    #[inline]
    #[must_use]
    pub fn as_str(self) -> &'a str {
        match self.0 {
            Source::Document(iri) => iri.as_str(),
            Source::Vocabulary(iri) => iri.as_str(),
        }
    }

    /// An owned copy.
    #[inline]
    #[must_use]
    pub fn to_iri(self) -> Iri<String> {
        match self.0 {
            Source::Document(iri) => iri.clone(),
            Source::Vocabulary(iri) => iri.to_owned(),
        }
    }
}

impl PartialEq for IriView<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for IriView<'_> {}

impl PartialOrd for IriView<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for IriView<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.as_str().cmp(other.as_str())
    }
}

impl Hash for IriView<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_str().hash(state);
    }
}

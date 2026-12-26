//! Borrowed IRIs.

use std::{
    cmp::Ordering,
    hash::{Hash, Hasher},
};

use iri_rfc3987::Iri;

/// A borrowed absolute IRI: valid, as only an [`Iri`] makes one.
///
/// Two are equal if their texts are.
#[derive(Clone, Copy, Debug)]
pub struct IriView<'a>(Source<'a>);

/// The parsed IRI: owning it need not parse it again.
#[derive(Clone, Copy, Debug)]
enum Source<'a> {
    Owned(&'a Iri<String>),
    Borrowed(&'a Iri<&'a str>),
}

impl<'a> IriView<'a> {
    pub(crate) const fn owned(iri: &'a Iri<String>) -> Self {
        Self(Source::Owned(iri))
    }

    pub(crate) const fn borrowed(iri: &'a Iri<&'a str>) -> Self {
        Self(Source::Borrowed(iri))
    }

    /// The IRI's text.
    #[inline]
    #[must_use]
    pub fn as_str(self) -> &'a str {
        match self.0 {
            Source::Owned(iri) => iri.as_str(),
            Source::Borrowed(iri) => iri.as_str(),
        }
    }

    /// An owned copy.
    #[inline]
    #[must_use]
    pub fn to_iri(self) -> Iri<String> {
        match self.0 {
            Source::Owned(iri) => iri.clone(),
            Source::Borrowed(iri) => iri.to_owned(),
        }
    }
}

impl<'a> From<&'a Iri<String>> for IriView<'a> {
    fn from(iri: &'a Iri<String>) -> Self {
        Self::owned(iri)
    }
}

impl<'a> From<&'a Iri<&'a str>> for IriView<'a> {
    fn from(iri: &'a Iri<&'a str>) -> Self {
        Self::borrowed(iri)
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

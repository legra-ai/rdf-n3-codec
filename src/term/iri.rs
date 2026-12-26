//! Borrowed IRIs.

use std::{
    cmp::Ordering,
    hash::{Hash, Hasher},
};

use iri_rfc3987::Iri;

/// A borrowed absolute IRI that is known to be valid.
///
/// It is free to obtain from an [`Iri`], which is validated already.
/// [`Self::new_unchecked`] is the only way around validation. Two are equal if
/// their texts are.
#[derive(Clone, Copy, Debug)]
pub struct IriView<'a>(Source<'a>);

/// The parsed IRI if there is one: owning it need not parse it again.
#[derive(Clone, Copy, Debug)]
enum Source<'a> {
    Owned(&'a Iri<String>),
    Borrowed(&'a Iri<&'a str>),
    Text(&'a str),
}

impl<'a> IriView<'a> {
    pub(crate) const fn owned(iri: &'a Iri<String>) -> Self {
        Self(Source::Owned(iri))
    }

    pub(crate) const fn borrowed(iri: &'a Iri<&'a str>) -> Self {
        Self(Source::Borrowed(iri))
    }

    /// Take `text` as an IRI without validating it.
    ///
    /// For text that another component has validated already. The writer
    /// copies it as it is: a `>` or a line break in it corrupts the output,
    /// and an otherwise invalid IRI makes a document that readers refuse.
    #[must_use]
    pub const fn new_unchecked(text: &'a str) -> Self {
        Self(Source::Text(text))
    }

    /// The IRI's text.
    #[inline]
    #[must_use]
    pub fn as_str(self) -> &'a str {
        match self.0 {
            Source::Owned(iri) => iri.as_str(),
            Source::Borrowed(iri) => iri.as_str(),
            Source::Text(text) => text,
        }
    }

    /// An owned copy.
    ///
    /// # Panics
    ///
    /// If [`Self::new_unchecked`] made this from text that is not an absolute
    /// IRI: the copy is parsed then.
    #[inline]
    #[must_use]
    pub fn to_iri(self) -> Iri<String> {
        match self.0 {
            Source::Owned(iri) => iri.clone(),
            Source::Borrowed(iri) => iri.to_owned(),
            Source::Text(text) => Iri::<String>::known(text),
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

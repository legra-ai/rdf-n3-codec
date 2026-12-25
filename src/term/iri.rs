//! Borrowed IRIs.

/// A borrowed absolute IRI, which the reader has validated.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct IriView<'a>(&'a str);

impl<'a> IriView<'a> {
    pub(crate) const fn new(text: &'a str) -> Self {
        Self(text)
    }

    /// The IRI's text.
    #[must_use]
    pub const fn as_str(self) -> &'a str {
        self.0
    }
}

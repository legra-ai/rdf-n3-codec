//! Borrowed literals.

use std::{
    fmt,
    hash::{Hash, Hasher},
};

use rdf_structural_model::{DatatypeOrigin, LanguageTag};

use super::IriView;

/// A borrowed language tag.
///
/// Two are equal if their spellings are; [`LanguageTag`] ignores case.
#[derive(Clone, Copy, Debug)]
pub struct LanguageView<'a>(&'a LanguageTag);

impl<'a> LanguageView<'a> {
    /// The tag in the document's spelling.
    #[must_use]
    pub fn as_str(self) -> &'a str {
        self.0.as_str()
    }

    /// An owned copy.
    #[must_use]
    pub fn to_tag(self) -> LanguageTag {
        self.0.clone()
    }
}

impl PartialEq for LanguageView<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for LanguageView<'_> {}

impl Hash for LanguageView<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_str().hash(state);
    }
}

/// A borrowed literal.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct LiteralView<'a> {
    lexical: &'a str,
    datatype: IriView<'a>,
    language: Option<LanguageView<'a>>,
    origin: DatatypeOrigin,
}

impl<'a> LiteralView<'a> {
    /// A literal with a datatype but no language tag. `origin` says whether a
    /// writer has to write the datatype out.
    #[must_use]
    pub const fn typed(lexical: &'a str, datatype: IriView<'a>, origin: DatatypeOrigin) -> Self {
        Self {
            lexical,
            datatype,
            language: None,
            origin,
        }
    }

    /// A literal with a language tag. Its `datatype` is `rdf:langString`.
    #[must_use]
    pub const fn tagged(
        lexical: &'a str,
        language: &'a LanguageTag,
        datatype: IriView<'a>,
    ) -> Self {
        Self {
            lexical,
            datatype,
            language: Some(LanguageView(language)),
            origin: DatatypeOrigin::Implied,
        }
    }

    /// The lexical form: escapes are decoded, and nothing else is changed.
    #[must_use]
    pub const fn lexical(self) -> &'a str {
        self.lexical
    }

    /// The datatype, written or implied.
    #[must_use]
    pub const fn datatype(self) -> IriView<'a> {
        self.datatype
    }

    /// The language tag, if any.
    #[must_use]
    pub const fn language(self) -> Option<LanguageView<'a>> {
        self.language
    }

    /// Whether the document wrote the datatype (`"a"^^xsd:string`) or its
    /// syntax implied it (`"a"`, `"a"@en`, `1`, `true`).
    #[must_use]
    pub const fn datatype_origin(self) -> DatatypeOrigin {
        self.origin
    }
}

impl fmt::Display for LiteralView<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.lexical)?;
        match self.language {
            Some(language) => write!(f, "@{}", language.as_str()),
            None => write!(f, "^^<{}>", self.datatype.as_str()),
        }
    }
}

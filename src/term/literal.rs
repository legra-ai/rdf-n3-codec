//! Borrowed literals.

use std::fmt;

use rdf_structural_model::DatatypeOrigin;

use super::IriView;
use crate::vocabulary::Vocabulary;

/// A borrowed language tag, which the reader has checked.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct LanguageView<'a>(&'a str);

impl<'a> LanguageView<'a> {
    /// The tag in the document's spelling.
    #[must_use]
    pub const fn as_str(self) -> &'a str {
        self.0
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
    pub(crate) const fn typed(lexical: &'a str, datatype: &'a str, origin: DatatypeOrigin) -> Self {
        Self {
            lexical,
            datatype: IriView::new(datatype),
            language: None,
            origin,
        }
    }

    pub(crate) const fn tagged(lexical: &'a str, language: &'a str) -> Self {
        Self {
            lexical,
            datatype: IriView::new(Vocabulary::LangString.as_str()),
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

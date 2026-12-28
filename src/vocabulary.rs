//! The IRIs that N3 syntax stands for.

use std::sync::LazyLock;

use iri_rfc3987::{Iri, IriParseError};

/// An IRI that the syntax implies.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Vocabulary {
    Type,
    First,
    Rest,
    Nil,
    LangString,
    DirLangString,
    Reifies,
    SameAs,
    Implies,
    ImpliedBy,
    String,
    Boolean,
    Integer,
    Decimal,
    Double,
}

impl Vocabulary {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Type => "http://www.w3.org/1999/02/22-rdf-syntax-ns#type",
            Self::First => "http://www.w3.org/1999/02/22-rdf-syntax-ns#first",
            Self::Rest => "http://www.w3.org/1999/02/22-rdf-syntax-ns#rest",
            Self::Nil => "http://www.w3.org/1999/02/22-rdf-syntax-ns#nil",
            Self::LangString => rdf_structural_model::RDF_LANG_STRING,
            Self::DirLangString => rdf_structural_model::RDF_DIR_LANG_STRING,
            Self::Reifies => rdf_structural_model::RDF_REIFIES,
            Self::SameAs => "http://www.w3.org/2002/07/owl#sameAs",
            Self::Implies => "http://www.w3.org/2000/10/swap/log#implies",
            Self::ImpliedBy => "http://www.w3.org/2000/10/swap/log#impliedBy",
            Self::String => rdf_structural_model::XSD_STRING,
            Self::Boolean => "http://www.w3.org/2001/XMLSchema#boolean",
            Self::Integer => "http://www.w3.org/2001/XMLSchema#integer",
            Self::Decimal => "http://www.w3.org/2001/XMLSchema#decimal",
            Self::Double => "http://www.w3.org/2001/XMLSchema#double",
        }
    }
}

/// The parsed IRIs, so that owning one copies its text and checks nothing.
#[derive(Debug)]
pub(crate) struct VocabularyIris([Iri<&'static str>; VocabularyIris::ALL.len()]);

impl VocabularyIris {
    /// In the order of the declaration.
    const ALL: [Vocabulary; 15] = [
        Vocabulary::Type,
        Vocabulary::First,
        Vocabulary::Rest,
        Vocabulary::Nil,
        Vocabulary::LangString,
        Vocabulary::DirLangString,
        Vocabulary::Reifies,
        Vocabulary::SameAs,
        Vocabulary::Implies,
        Vocabulary::ImpliedBy,
        Vocabulary::String,
        Vocabulary::Boolean,
        Vocabulary::Integer,
        Vocabulary::Decimal,
        Vocabulary::Double,
    ];

    /// The table that all readers use. It holds only constants. Parsing them
    /// for every reader costs more than reading a small document.
    pub(crate) fn shared() -> &'static Self {
        static SHARED: LazyLock<VocabularyIris> = LazyLock::new(VocabularyIris::new);
        &SHARED
    }

    fn new() -> Self {
        Self(Self::ALL.map(|iri| Self::parse(iri.as_str())))
    }

    /// Every text is an IRI, as a test shows.
    fn parse(text: &'static str) -> Iri<&'static str> {
        Iri::parse(text).unwrap_or_else(|error: IriParseError| panic!("<{text}>: {error}"))
    }

    pub(crate) const fn get(&self, iri: Vocabulary) -> &Iri<&'static str> {
        &self.0[iri as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::VocabularyIris;

    #[test]
    fn the_table_is_in_order() {
        let table = VocabularyIris::shared();
        for iri in VocabularyIris::ALL {
            assert_eq!(table.get(iri).as_str(), iri.as_str());
        }
    }
}

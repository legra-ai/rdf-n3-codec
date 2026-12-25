//! The IRIs that N3 syntax stands for.

/// An IRI that the syntax implies.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Vocabulary {
    Type,
    First,
    Rest,
    Nil,
    LangString,
    DirLangString,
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

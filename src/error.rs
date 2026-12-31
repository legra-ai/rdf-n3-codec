//! Why reading stopped.

use std::{fmt, io};

use iri_namespace::ExpansionError;
use rdf_structural_model::ModelError;

use crate::quantifiers::QuantifierLimit;

/// A failure of the source, the document, or a limit. Each stops the reader.
#[derive(Debug)]
#[non_exhaustive]
pub enum ReadError {
    /// The source failed.
    Io(io::Error),
    /// The document is not N3: what was expected instead.
    Syntax(&'static str),
    /// A prefixed name or IRI that does not expand to a valid IRI.
    Name(ExpansionError),
    /// A relative IRI where no base is in force. Set one with
    /// [`N3Reader::with_base`](crate::N3Reader::with_base) or in the document.
    RelativeIri {
        /// The reference as the document writes it.
        reference: Box<str>,
    },
    /// The tag after a string is not a well-formed language tag.
    Language(ModelError),
    /// Syntax that the reader knows but does not read.
    Unsupported(&'static str),
    /// A token or a resolved IRI is longer than allowed.
    TokenLimit {
        /// The limit in bytes.
        limit: usize,
    },
    /// The document declares too many prefixes.
    PrefixLimit {
        /// The limit.
        limit: usize,
    },
    /// The prefixes in force and their namespaces are too long together. See
    /// [`N3Reader::with_namespace_limit`](crate::N3Reader::with_namespace_limit).
    NamespaceLimit {
        /// The limit in bytes.
        limit: usize,
    },
    /// The base is longer than an IRI may be that it makes longer. The reader
    /// resolves no relative reference against it. See
    /// [`crate::N3Reader::with_resolved_iri_limit`].
    BaseLimit {
        /// The limit in bytes.
        limit: usize,
    },
    /// Formulas, lists and property lists nest too deep.
    NestingLimit {
        /// The limit in levels.
        limit: usize,
    },
    /// The terms that open structures hold take too much text together.
    HeldTextLimit {
        /// The limit in bytes.
        limit: usize,
    },
    /// Too many names of `@forAll` and `@forSome` are in scope.
    QuantifierLimit {
        /// The limit.
        limit: usize,
    },
    /// `@keywords` lists too many words that are no N3 keywords.
    KeywordLimit {
        /// The limit.
        limit: usize,
    },
    /// The comments that the caller has not taken hold too much. See
    /// [`N3Reader::with_comments`](crate::N3Reader::with_comments).
    CommentLimit {
        /// The limit in bytes.
        limit: usize,
    },
    /// An earlier pull failed.
    Stopped,
}

impl ReadError {
    /// Whether the document needs more than a limit of the reader allows, so
    /// that a reader with another limit may read it.
    #[must_use]
    pub const fn is_limit(&self) -> bool {
        match self {
            Self::TokenLimit { .. }
            | Self::PrefixLimit { .. }
            | Self::NamespaceLimit { .. }
            | Self::BaseLimit { .. }
            | Self::NestingLimit { .. }
            | Self::HeldTextLimit { .. }
            | Self::QuantifierLimit { .. }
            | Self::KeywordLimit { .. }
            | Self::CommentLimit { .. } => true,
            Self::Io(_)
            | Self::Syntax(_)
            | Self::Name(_)
            | Self::RelativeIri { .. }
            | Self::Language(_)
            | Self::Unsupported(_)
            | Self::Stopped => false,
        }
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "N3 input failed: {error}"),
            Self::Syntax(expected) => write!(f, "expected {expected}"),
            Self::Name(error) => write!(f, "{error}"),
            Self::RelativeIri { reference } => {
                write!(f, "relative IRI <{reference}> without a base")
            }
            Self::Language(error) => write!(f, "{error}"),
            Self::Unsupported(feature) => write!(f, "unsupported N3 syntax: {feature}"),
            Self::TokenLimit { limit } => write!(f, "token or resolved IRI exceeds {limit} bytes"),
            Self::PrefixLimit { limit } => write!(f, "prefix count exceeds {limit}"),
            Self::BaseLimit { limit } => write!(
                f,
                "the base IRI exceeds {limit} bytes, so nothing is resolved against it"
            ),
            Self::NamespaceLimit { limit } => {
                write!(f, "prefixes and their namespaces exceed {limit} bytes")
            }
            Self::NestingLimit { limit } => {
                write!(f, "formulas and lists nest deeper than {limit} levels")
            }
            Self::HeldTextLimit { limit } => {
                write!(f, "terms of open structures exceed {limit} bytes")
            }
            Self::QuantifierLimit { limit } => write!(f, "quantified names exceed {limit}"),
            Self::KeywordLimit { limit } => write!(f, "unknown keywords exceed {limit}"),
            Self::CommentLimit { limit } => write!(f, "comments exceed {limit} bytes"),
            Self::Stopped => f.write_str("reader stopped after an error"),
        }
    }
}

impl std::error::Error for ReadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Name(error) => Some(error),
            Self::Language(error) => Some(error),
            _ => None,
        }
    }
}

impl From<QuantifierLimit> for ReadError {
    fn from(limit: QuantifierLimit) -> Self {
        match limit {
            QuantifierLimit::Names(limit) => Self::QuantifierLimit { limit },
            QuantifierLimit::Bytes(limit) => Self::HeldTextLimit { limit },
        }
    }
}

impl From<ExpansionError> for ReadError {
    fn from(error: ExpansionError) -> Self {
        Self::Name(error)
    }
}

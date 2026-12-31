//! Why writing stopped.

use std::{fmt, io};

use crate::{quantifiers::QuantifierLimit, term::FormulaId};

/// A failure of the sink, an item that N3 cannot write, or a limit. Each stops
/// the writer.
#[derive(Debug)]
#[non_exhaustive]
pub enum WriteError {
    /// The sink failed.
    Io(io::Error),
    /// The item belongs to a formula that is not the innermost open one.
    OtherFormula(FormulaId),
    /// A formula must have a higher number than those before it.
    FormulaOrder(FormulaId),
    /// The term is a formula that was not written, or that another statement
    /// used. N3 has no way to refer to a formula a second time.
    UnavailableFormula(FormulaId),
    /// A formula or list is open where the document must be between two
    /// statements.
    Incomplete,
    /// The statement marked as a link of a list does not continue one.
    List(&'static str),
    /// A blank node of another formula, which N3 cannot refer to.
    OtherBlankNode {
        /// The node's label.
        label: Box<str>,
    },
    /// The text is not a blank node label.
    BlankNodeLabel(Box<str>),
    /// The text is not the name of a variable.
    VariableName(Box<str>),
    /// No quantifier in force declares the variable.
    UndeclaredVariable(Box<str>),
    /// A quantifier in force makes this IRI a variable.
    QuantifiedIri(Box<str>),
    /// `rdf:langString` and `rdf:dirLangString` need a language tag.
    MissingLanguage,
    /// The prefix label is not one that N3 allows.
    Prefix(Box<str>),
    /// Too many prefixes are declared.
    PrefixLimit {
        /// The limit.
        limit: usize,
    },
    /// The writer's [`Dialect`](crate::Dialect) does not have this syntax.
    Unsupported(&'static str),
    /// Formulas or triple terms nest too deep.
    NestingLimit {
        /// The limit in levels.
        limit: usize,
    },
    /// Too many quantified names are in scope.
    QuantifierLimit {
        /// The limit.
        limit: usize,
    },
    /// Open formulas, and formulas and lists that no statement has used yet,
    /// take too much text.
    HeldTextLimit {
        /// The limit in bytes.
        limit: usize,
    },
    /// An earlier write failed or was dropped.
    Stopped,
}

impl WriteError {
    /// Whether the item needs more than a limit of the writer allows.
    #[must_use]
    pub const fn is_limit(&self) -> bool {
        match self {
            Self::PrefixLimit { .. }
            | Self::NestingLimit { .. }
            | Self::QuantifierLimit { .. }
            | Self::HeldTextLimit { .. } => true,
            Self::Io(_)
            | Self::OtherFormula(_)
            | Self::FormulaOrder(_)
            | Self::UnavailableFormula(_)
            | Self::Incomplete
            | Self::List(_)
            | Self::OtherBlankNode { .. }
            | Self::BlankNodeLabel(_)
            | Self::VariableName(_)
            | Self::UndeclaredVariable(_)
            | Self::QuantifiedIri(_)
            | Self::MissingLanguage
            | Self::Prefix(_)
            | Self::Unsupported(_)
            | Self::Stopped => false,
        }
    }
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "N3 output failed: {error}"),
            Self::OtherFormula(id) => write!(f, "formula {id} is not the innermost open one"),
            Self::FormulaOrder(id) => write!(f, "formula {id} opens after one with its number"),
            Self::UnavailableFormula(id) => {
                write!(f, "formula {id} is not written, or already used")
            }
            Self::Incomplete => f.write_str("a formula or list is still open"),
            Self::List(reason) => write!(f, "not a list: {reason}"),
            Self::OtherBlankNode { label } => {
                write!(f, "blank node {label:?} belongs to another formula")
            }
            Self::BlankNodeLabel(label) => write!(f, "invalid blank node label {label:?}"),
            Self::VariableName(name) => write!(f, "invalid variable name {name:?}"),
            Self::UndeclaredVariable(name) => write!(f, "no quantifier declares <{name}>"),
            Self::QuantifiedIri(iri) => write!(f, "a quantifier makes <{iri}> a variable"),
            Self::MissingLanguage => f.write_str("the datatype needs a language tag"),
            Self::Prefix(label) => write!(f, "invalid prefix {label:?}"),
            Self::PrefixLimit { limit } => write!(f, "prefix count exceeds {limit}"),
            Self::Unsupported(syntax) => write!(f, "the dialect has no {syntax}"),
            Self::NestingLimit { limit } => {
                write!(
                    f,
                    "formulas or triple terms nest deeper than {limit} levels"
                )
            }
            Self::QuantifierLimit { limit } => write!(f, "quantified names exceed {limit}"),
            Self::HeldTextLimit { limit } => write!(f, "text that waits exceeds {limit} bytes"),
            Self::Stopped => f.write_str("writer stopped after an error"),
        }
    }
}

impl std::error::Error for WriteError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<QuantifierLimit> for WriteError {
    fn from(limit: QuantifierLimit) -> Self {
        match limit {
            QuantifierLimit::Names(limit) => Self::QuantifierLimit { limit },
            QuantifierLimit::Bytes(limit) => Self::HeldTextLimit { limit },
        }
    }
}

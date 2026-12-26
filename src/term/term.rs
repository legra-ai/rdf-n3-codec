//! Any N3 term.

use std::fmt;

use super::{BlankNodeView, FormulaId, IriView, LiteralView, TripleView, VariableView};

/// A term in any position of a statement: N3 allows each kind everywhere.
///
/// Lists are not among them. They arrive as `rdf:first` and `rdf:rest`
/// statements, marked [`StatementOrigin::List`](crate::StatementOrigin::List).
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Term<'a> {
    /// An absolute IRI.
    Iri(IriView<'a>),
    /// A blank node of the statement's formula.
    BlankNode(BlankNodeView<'a>),
    /// A literal.
    Literal(LiteralView<'a>),
    /// A variable.
    Variable(VariableView<'a>),
    /// A formula, whose statements arrived before.
    Formula(FormulaId),
    /// An RDF 1.2 triple term, `<<( … )>>`. The three terms are of any kind
    /// that makes no statements. In the triple of a statement that is annotated
    /// they can also be a formula or the first node of a list.
    Triple(TripleView<'a>),
}

impl fmt::Display for Term<'_> {
    /// For people: close to N3, but not meant to be read back.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Iri(iri) => write!(f, "<{}>", iri.as_str()),
            Self::BlankNode(blank) => write!(f, "_:{}", blank.label()),
            Self::Literal(literal) => write!(f, "{literal}"),
            Self::Variable(variable) => write!(f, "?{}", variable.name()),
            Self::Formula(formula) => write!(f, "{formula}"),
            Self::Triple(triple) => write!(f, "{triple}"),
        }
    }
}

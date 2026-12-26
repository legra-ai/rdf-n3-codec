//! Owned copies of lent items, as values of `rdf-structural-model`.

use iri_rfc3987::Iri;
use rdf_structural_model::{
    BlankNodeId, GeneralizedTerm, GeneralizedTriple, Literal, LiteralFacets, LiteralMetadata,
    ModelError,
};

use crate::{
    item::Statement,
    term::{BlankNodeView, FormulaId, LiteralView, Term, TripleView, VariableKind, VariableView},
};

/// The terms that N3 has and RDF has not.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum N3Extension {
    /// A variable.
    Variable {
        /// How the document introduced it.
        kind: VariableKind,
        /// `x` for `?x`, otherwise the full IRI.
        name: String,
        /// The formula over which it ranges.
        scope: FormulaId,
    },
    /// A formula.
    Formula(FormulaId),
}

/// An owned N3 term.
pub type N3Term = GeneralizedTerm<String, N3Extension>;
/// An owned N3 triple.
pub type N3Triple = GeneralizedTriple<String, N3Extension>;

impl BlankNodeView<'_> {
    /// An owned copy in `scope`, which the caller picks for each document.
    ///
    /// A node of the document keeps its label. The label of a node in a
    /// formula gets the formula's number in braces in front (`{3}x`), so that
    /// equal labels of two formulas stay two nodes.
    ///
    /// # Errors
    ///
    /// None for a node that a reader lent, which always has a label.
    pub fn to_blank_node(self, scope: &Iri<String>) -> Result<BlankNodeId, ModelError> {
        let label = if self.formula().is_document() {
            self.label().to_owned()
        } else {
            format!("{}{}", self.formula(), self.label())
        };
        BlankNodeId::try_new(scope.clone(), label)
    }
}

impl LiteralView<'_> {
    /// An owned copy.
    ///
    /// # Errors
    ///
    /// None for a literal that a reader lent, which has checked it.
    pub fn to_literal(self) -> Result<Literal, ModelError> {
        match self.language() {
            Some(language) => Literal::try_new(
                self.lexical().to_owned(),
                LiteralMetadata::new(
                    self.datatype().to_iri(),
                    match self.direction() {
                        None => LiteralFacets::Language(language.to_tag()),
                        Some(direction) => LiteralFacets::Directional {
                            language: language.to_tag(),
                            direction,
                        },
                    },
                ),
            ),
            None => Literal::typed(self.lexical(), self.datatype().to_iri()),
        }
    }
}

impl VariableView<'_> {
    /// An owned copy.
    #[must_use]
    pub fn to_extension(self) -> N3Extension {
        N3Extension::Variable {
            kind: self.kind(),
            name: self.name().to_owned(),
            scope: self.scope(),
        }
    }
}

impl Term<'_> {
    /// An owned copy, with blank nodes in `scope`: see
    /// [`BlankNodeView::to_blank_node`].
    ///
    /// # Errors
    ///
    /// None for a term that a reader lent.
    pub fn to_generalized(self, scope: &Iri<String>) -> Result<N3Term, ModelError> {
        Ok(match self {
            Self::Iri(iri) => N3Term::Iri(iri.to_iri()),
            Self::BlankNode(blank) => N3Term::BlankNode(blank.to_blank_node(scope)?),
            Self::Literal(literal) => N3Term::Literal(literal.to_literal()?),
            Self::Variable(variable) => N3Term::Extension(variable.to_extension()),
            Self::Formula(formula) => N3Term::Extension(N3Extension::Formula(formula)),
            Self::Triple(triple) => N3Term::Triple(Box::new(triple.to_generalized(scope)?)),
        })
    }
}

impl TripleView<'_> {
    /// An owned copy, with blank nodes in `scope`.
    ///
    /// # Errors
    ///
    /// None for a triple that a reader lent.
    pub fn to_generalized(self, scope: &Iri<String>) -> Result<N3Triple, ModelError> {
        Ok(N3Triple::new(
            self.subject().to_generalized(scope)?,
            self.predicate().to_generalized(scope)?,
            self.object().to_generalized(scope)?,
        ))
    }
}

impl Statement<'_> {
    /// An owned copy of the triple, with blank nodes in `scope`.
    ///
    /// # Errors
    ///
    /// None for a statement that a reader lent.
    pub fn to_generalized(&self, scope: &Iri<String>) -> Result<N3Triple, ModelError> {
        Ok(N3Triple::new(
            self.subject.to_generalized(scope)?,
            self.predicate.to_generalized(scope)?,
            self.object.to_generalized(scope)?,
        ))
    }
}

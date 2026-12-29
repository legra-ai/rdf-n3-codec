//! Notation3 for a program that takes any ontology format.

use std::num::NonZeroUsize;

use iri_rfc3987::Iri;
use owl_structural_model::{
    DocumentBytes, DocumentSyntax, FormatError, FormatInput, PassedOver, TripleFormat, TripleReader,
};
use rdf_structural_model::{Subject, Term as RdfTerm, Triple};
use tokio::io::{AsyncRead, BufReader};

use crate::{Item, N3Reader, ReadError, ReadLimits, Term};

/// Reads the triples of Notation3 documents that are RDF graphs, for a loader
/// or a tool that takes any [`TripleFormat`].
///
/// OWL 2 gives no meaning to a formula, such as a rule, or to a variable. A
/// document with one of those is refused with an error of the kind
/// [`Refused`](owl_structural_model::FormatErrorKind::Refused): without it, it
/// would say something else.
///
/// A blank node is scoped to its document, and a relative IRI is resolved
/// against its location. A token has at most 1 MiB, and a document at most 4096
/// prefixes; the other limits are those of [`N3Reader`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct N3Format;

/// The triples of one Notation3 document.
pub struct N3Triples<R> {
    // Boxed, because its state is large.
    reader: Box<N3Reader<BufReader<R>>>,
    scope: Iri<String>,
}

impl N3Format {
    const LIMITS: ReadLimits = ReadLimits {
        token_bytes: NonZeroUsize::new(1 << 20).expect("1 MiB is not zero"),
        prefixes: 4096,
    };
}

impl TripleFormat for N3Format {
    type Triples<S>
        = N3Triples<S::Reader>
    where
        S: DocumentBytes + 'static;

    fn reads(&self, syntax: DocumentSyntax) -> bool {
        syntax == DocumentSyntax::N3
    }

    async fn triples<S: DocumentBytes + 'static>(
        &self,
        input: &mut FormatInput<'_, S>,
    ) -> Result<Self::Triples<S>, FormatError> {
        let scope = input.location().iri().clone();
        let bytes = BufReader::new(input.read().await?);
        let reader = N3Reader::new(bytes, Self::LIMITS)
            .with_base(scope.clone())
            .with_item_positions();
        Ok(N3Triples {
            reader: Box::new(reader),
            scope,
        })
    }
}

impl<R: AsyncRead + Send + Unpin> TripleReader for N3Triples<R> {
    async fn next_triple(&mut self) -> Result<Option<Triple>, FormatError> {
        loop {
            let triple = match self.reader.lend_item().await {
                Ok(Some(Item::Statement(statement))) => InRdf(&self.scope).triple([
                    statement.subject,
                    statement.predicate,
                    statement.object,
                ]),
                // Its variable is refused where a statement uses it.
                Ok(Some(Item::Quantifier(_))) => continue,
                Ok(Some(Item::FormulaStart { .. } | Item::FormulaEnd { .. })) => {
                    Err(FormatError::refused(InRdf::FORMULA))
                }
                Ok(None) => return Ok(None),
                Err(error) => {
                    return Err(error.into_format_error().at(self.reader.error_position()));
                }
            };
            return match triple {
                Ok(triple) => Ok(Some(triple)),
                Err(error) => Err(error.at(self.reader.item_position())),
            };
        }
    }

    /// What is no RDF is an error, and is not left out.
    fn passed_over(&self) -> PassedOver {
        PassedOver::NOTHING
    }
}

/// Makes RDF of N3, with the blank nodes in this scope.
struct InRdf<'a>(&'a Iri<String>);

impl InRdf<'_> {
    const FORMULA: &'static str = "a formula or rule of Notation3 has no meaning in OWL 2";
    const NOT_RDF: &'static str = "a statement with a variable, or without an IRI as its \
                                   predicate and an IRI or blank node as its subject, has no \
                                   meaning in OWL 2";

    fn triple(&self, terms: [Term<'_>; 3]) -> Result<Triple, FormatError> {
        let [subject, predicate, object] = terms;
        let subject = match subject {
            Term::Iri(iri) => Subject::Iri(iri.to_iri()),
            Term::BlankNode(node) => {
                Subject::BlankNode(node.to_blank_node(self.0).map_err(FormatError::decode)?)
            }
            Term::Literal(_) | Term::Triple(_) | Term::Variable(_) => {
                return Err(FormatError::refused(Self::NOT_RDF));
            }
            Term::Formula(_) => return Err(FormatError::refused(Self::FORMULA)),
        };
        let Term::Iri(predicate) = predicate else {
            return Err(FormatError::refused(Self::NOT_RDF));
        };
        Ok(Triple::new(
            subject,
            predicate.to_iri(),
            self.object(object)?,
        ))
    }

    fn object(&self, object: Term<'_>) -> Result<RdfTerm, FormatError> {
        Ok(match object {
            Term::Iri(iri) => RdfTerm::Iri(iri.to_iri()),
            Term::BlankNode(node) => {
                RdfTerm::BlankNode(node.to_blank_node(self.0).map_err(FormatError::decode)?)
            }
            Term::Literal(literal) => {
                RdfTerm::Literal(literal.to_literal().map_err(FormatError::decode)?)
            }
            Term::Triple(triple) => RdfTerm::triple(self.triple(triple.terms())?),
            Term::Variable(_) => return Err(FormatError::refused(Self::NOT_RDF)),
            Term::Formula(_) => return Err(FormatError::refused(Self::FORMULA)),
        })
    }
}

impl ReadError {
    fn into_format_error(self) -> FormatError {
        match self {
            Self::Io(error) => FormatError::read_failed(error),
            Self::TokenLimit { .. }
            | Self::PrefixLimit { .. }
            | Self::NestingLimit { .. }
            | Self::HeldTextLimit { .. }
            | Self::QuantifierLimit { .. }
            | Self::KeywordLimit { .. }
            | Self::CommentLimit { .. } => FormatError::limit(self),
            Self::Syntax(_)
            | Self::Name(_)
            | Self::RelativeIri { .. }
            | Self::Language(_)
            | Self::Unsupported(_)
            | Self::Stopped => FormatError::decode(self),
        }
    }
}

impl<R> std::fmt::Debug for N3Triples<R> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("N3Triples").finish_non_exhaustive()
    }
}

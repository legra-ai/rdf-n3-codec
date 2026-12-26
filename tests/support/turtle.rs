//! Turtle 1.2 documents, read with an independent parser.

use rdf_structural_model::{DatasetItem, LiteralFacets, Subject, Term, Triple};
use rdf_turtle_codec::{RdfVersion, ReadError, ReadLimits, Syntax, TurtleReader};

use super::{
    LIMITS,
    graph::{Graph, Node},
    iri,
};

/// The triples of `text`, or why it is no Turtle.
pub async fn read(text: &[u8], base: &str) -> Result<Graph, ReadError> {
    let limits = ReadLimits {
        token_bytes: LIMITS.token_bytes,
        prefixes: LIMITS.prefixes,
    };
    let scope = iri("urn:scope");
    let mut reader = TurtleReader::new(text, Syntax::Turtle, RdfVersion::V12, scope, limits)
        .with_base(iri(base))?;
    let mut graph = Graph::default();
    while let Some(item) = reader.next_item().await? {
        if let DatasetItem::Quad(quad) = item {
            let [subject, predicate, object] = nodes(quad.triple());
            let document = Node::Fixed("{0}".to_owned());
            graph.rows.insert([document, subject, predicate, object]);
        }
    }
    Ok(graph)
}

fn nodes(triple: &Triple) -> [Node; 3] {
    let fixed = |iri: &str| Node::Fixed(format!("<{iri}>"));
    let subject = match triple.subject() {
        Subject::Iri(iri) => fixed(iri.as_str()),
        Subject::BlankNode(node) => Node::Free(node.label().to_owned()),
        Subject::Extension(never) => match *never {},
    };
    let object = match triple.object() {
        Term::Iri(iri) => fixed(iri.as_str()),
        Term::BlankNode(node) => Node::Free(node.label().to_owned()),
        Term::Triple(triple) => Node::Triple(Box::new(nodes(triple))),
        Term::Literal(literal) => {
            let node = |language| {
                Node::literal(
                    literal.lexical(),
                    literal.metadata().datatype().as_str(),
                    language,
                )
            };
            match literal.metadata().facets() {
                LiteralFacets::None => node(None),
                LiteralFacets::Language(language) => node(Some(language.as_str())),
                LiteralFacets::Directional {
                    language,
                    direction,
                } => node(Some(language.as_str())).directed(*direction),
            }
        }
        Term::Extension(never) => match *never {},
    };
    [subject, fixed(triple.predicate().as_str()), object]
}

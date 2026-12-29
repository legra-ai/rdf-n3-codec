//! Notation3 as a format for a program that takes any.
#![cfg(feature = "format")]

mod unreliable;

use std::{num::NonZeroU64, sync::Arc};

use iri_rfc3987::Iri;
use owl_structural_model::{
    DocumentBytes, DocumentLocation, DocumentSyntax, FormatError, FormatErrorKind, FormatInput,
    TripleFormat, TripleReader,
};
use rdf_n3_codec::{N3Format, ReadError};
use rdf_structural_model::{Subject, Term, Triple};
use unreliable::Unreliable;

const SHOP: &str = "@prefix e: <urn:e:> .\ne:a e:p [ e:q <item> ] .\n";

fn location(iri: &str) -> DocumentLocation {
    DocumentLocation::new(Iri::parse(iri).expect("an IRI").into())
}

/// The triples of `source`, up to the first error.
async fn read<S: DocumentBytes + 'static>(
    source: S,
    location: &str,
) -> (Vec<Triple>, Option<FormatError>) {
    let location = self::location(location);
    let mut input = FormatInput::new(source, &location, DocumentSyntax::N3);
    let mut reader = N3Format.triples(&mut input).await.unwrap();
    let mut triples = Vec::new();
    loop {
        match reader.next_triple().await {
            Ok(Some(triple)) => triples.push(triple),
            Ok(None) => {
                assert!(reader.passed_over().is_nothing());
                return (triples, None);
            }
            Err(error) => return (triples, Some(error)),
        }
    }
}

fn text(text: &str) -> Arc<[u8]> {
    text.as_bytes().into()
}

#[tokio::test]
async fn it_gives_the_triples_of_the_document_at_its_location() {
    assert!(N3Format.reads(DocumentSyntax::N3));
    assert!(!N3Format.reads(DocumentSyntax::Turtle));
    let (here, error) = read(text(SHOP), "file:///data/shop").await;
    assert!(error.is_none(), "{error:?}");
    let (there, _) = read(text(SHOP), "file:///other/shop").await;
    let item = |triples: &[Triple]| {
        triples.iter().find_map(|triple| match triple.object() {
            Term::Iri(iri) => Some(iri.as_str().to_owned()),
            _ => None,
        })
    };
    assert_eq!(item(&here).as_deref(), Some("file:///data/item"));
    assert_eq!(item(&there).as_deref(), Some("file:///other/item"));
    let node = |triples: &[Triple]| {
        triples.iter().find_map(|triple| match triple.subject() {
            Subject::BlankNode(node) => Some(node.clone()),
            _ => None,
        })
    };
    assert!(node(&here).is_some());
    assert_ne!(node(&here), node(&there));
}

#[tokio::test]
async fn an_error_has_its_line_and_the_error_of_the_codec() {
    let document = format!("{SHOP}e:b e:p .\n");
    let (triples, error) = read(text(&document), "file:///shop").await;
    let error = error.expect("an error");
    assert_eq!(triples.len(), 2);
    assert_eq!(error.kind(), FormatErrorKind::Decode);
    assert_eq!(error.position().map(|at| at.line()), NonZeroU64::new(3));
    assert!(error.cause().unwrap().is::<ReadError>());
}

/// A valid document beyond a limit is not a broken one.
#[tokio::test]
async fn a_document_beyond_a_limit_is_an_error_of_that_kind() {
    let document = format!("{SHOP}e:b e:p \"{}\" .\n", "x".repeat(2 << 20));
    let (_, error) = read(text(&document), "file:///shop").await;
    let error = error.expect("an error");
    assert_eq!(error.kind(), FormatErrorKind::Limit, "{error}");
}

/// A connection that breaks after the statements is not the fault of the
/// document.
#[tokio::test]
async fn a_source_that_fails_halfway_is_not_a_broken_document() {
    let source = Unreliable {
        text: SHOP.to_owned(),
        whole: 0,
    };
    let (triples, error) = read(source, "file:///shop").await;
    let error = error.expect("an error");
    assert_eq!(triples.len(), 2);
    assert_eq!(error.kind(), FormatErrorKind::Source, "{error}");
}

/// Without its rule or its variable, the document would say something else.
#[tokio::test]
async fn what_is_no_rdf_is_refused_where_it_is() {
    for statement in [
        "{ ?x e:p e:c } => { ?x e:q e:c } .",
        "e:b e:p ?x .",
        "?x e:p e:b .",
        "\"b\" e:p e:c .",
        "e:b \"p\" e:c .",
        "_:b _:p e:c .",
    ] {
        let (triples, error) = read(text(&format!("{SHOP}{statement}\n")), "file:///shop").await;
        let error = error.expect(statement);
        assert_eq!(triples.len(), 2, "{statement}");
        assert_eq!(error.kind(), FormatErrorKind::Refused, "{statement}");
        assert_eq!(error.position().map(|at| at.line()), NonZeroU64::new(3));
    }
}

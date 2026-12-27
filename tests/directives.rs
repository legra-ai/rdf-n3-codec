//! Prefixes and the base.

mod support;

use rdf_n3_codec::{N3Reader, ReadError};
use support::{LIMITS, drain, error, iri};

#[tokio::test]
async fn directives() {
    let document = "PREFIX e: <urn:f:> prefix : <#> @base <http://b.example/x/y> . BASE <../z>
        e:a :b <c> . { @prefix e: <urn:g:> . e:a :b () } :c e:d .";
    let mut reader = N3Reader::new(document.as_bytes(), LIMITS).with_base(iri("http://a.example/"));
    let (items, error) = drain(&mut reader).await;
    assert!(error.is_none(), "{error:?}");
    let nil = "<http://www.w3.org/1999/02/22-rdf-syntax-ns#nil>";
    assert_eq!(
        items,
        [
            "Written {0}: <urn:f:a> <http://a.example/#b> <http://b.example/c>".to_owned(),
            "start {1} in {0}".to_owned(),
            format!("Written {{1}}: <urn:g:a> <http://a.example/#b> {nil}"),
            "end {1}".to_owned(),
            "Written {0}: {1} <http://a.example/#c> <urn:g:d>".to_owned(),
        ]
    );
    let declared: Vec<(&str, &str)> = reader
        .prefixes()
        .iter()
        .map(|binding| (binding.label().as_str(), binding.namespace().as_str()))
        .collect();
    assert_eq!(declared, [("e", "urn:g:"), ("", "http://a.example/#")]);
    assert_eq!(
        reader.prefixes().base().unwrap().as_str(),
        "http://b.example/z"
    );
}

#[tokio::test]
async fn the_empty_prefix_without_a_declaration() {
    let read = async |implied| {
        let mut reader = N3Reader::new(":a :b :c .".as_bytes(), LIMITS)
            .with_base(iri("http://b.example/d"))
            .with_implied_default_prefix(implied);
        let result = drain(&mut reader).await;
        assert!(reader.prefixes().is_empty(), "nothing is declared");
        result
    };
    let base = "http://b.example/d#";
    assert_eq!(
        read(true).await.0,
        [format!("Written {{0}}: <{base}a> <{base}b> <{base}c>")]
    );
    assert!(matches!(read(false).await.1, Some(ReadError::Name(_))));
    assert!(matches!(error(":a :b :c .").await, ReadError::Name(_)));
}

/// A reference without a path takes the path of the base as it is written
/// (RFC 3986 section 5.2.2); every other relative one loses its dot segments.
#[tokio::test]
async fn a_base_keeps_its_dot_segments() {
    let base = "http://e.org/a/../b";
    let statements = "@prefix : <#> . <> <#p> <?q> . <c> <../c> :o .";
    let expected = [
        format!("Written {{0}}: <{base}> <{base}#p> <{base}?q>"),
        format!("Written {{0}}: <http://e.org/c> <http://e.org/c> <{base}#o>"),
    ];
    let mut reader = N3Reader::new(statements.as_bytes(), LIMITS).with_base(iri(base));
    let (items, error) = drain(&mut reader).await;
    assert!(error.is_none(), "{error:?}");
    assert_eq!(items, expected);
    let declared = format!("@base <{base}> . {statements}");
    let mut reader = N3Reader::new(declared.as_bytes(), LIMITS);
    assert_eq!(drain(&mut reader).await.0, expected);
}

/// What follows the last slash of the base is replaced before dot segments
/// are removed (RFC 3986 section 5.2.3), so `..` there goes nowhere.
#[tokio::test]
async fn a_last_segment_of_dots_in_the_base_is_replaced() {
    let base = "http://e.org/a/b/..";
    let statements = "@prefix d: <z> . <x> <../x> <./y> . <> <#p> d: .";
    let expected = [
        "Written {0}: <http://e.org/a/b/x> <http://e.org/a/x> <http://e.org/a/b/y>".to_owned(),
        format!("Written {{0}}: <{base}> <{base}#p> <http://e.org/a/b/z>"),
    ];
    let mut reader = N3Reader::new(statements.as_bytes(), LIMITS).with_base(iri(base));
    let (items, error) = drain(&mut reader).await;
    assert!(error.is_none(), "{error:?}");
    assert_eq!(items, expected);
    let declared = format!("@base <{base}> . {statements}");
    let mut reader = N3Reader::new(declared.as_bytes(), LIMITS);
    assert_eq!(drain(&mut reader).await.0, expected);
}

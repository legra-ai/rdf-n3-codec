//! Prefixes and the base.

mod support;

use rdf_n3_codec::{MemoryBudget, N3Reader, ReadError};
use support::{LIMITS, Pieces, drain, error, iri};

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

#[tokio::test]
async fn the_empty_prefix_follows_every_kind_of_base() {
    for (base, namespace) in [
        ("http://b.example", "http://b.example#"),
        ("http://b.example/d?q#old", "http://b.example/d?q#"),
        ("urn:example:d", "urn:example:d#"),
        ("mailto:a@b.example", "mailto:a@b.example#"),
        ("file:///d/e.n3", "file:///d/e.n3#"),
    ] {
        let given = cut(":a :b :c .", Some(base)).await;
        let declared = cut(&format!("@base <{base}> . :a :b :c ."), None).await;
        let expected = format!("Written {{0}}: <{namespace}a> <{namespace}b> <{namespace}c>");
        for (items, error) in [given, declared] {
            assert!(error.is_none(), "{base}: {error:?}");
            assert_eq!(items, [expected.as_str()], "{base}");
        }
    }
}

/// The items of `document`, however it is cut.
async fn cut(document: &str, base: Option<&str>) -> (Vec<String>, Option<ReadError>) {
    let mut results = Vec::new();
    for piece in [4096, 1, 3] {
        let mut reader = N3Reader::new(Pieces::of(document.as_bytes(), piece), LIMITS)
            .with_memory_budget(MemoryBudget::new(512))
            .unwrap();
        if let Some(base) = base {
            reader = reader.with_base(iri(base));
        }
        results.push(drain(&mut reader).await);
    }
    let (items, error) = results.swap_remove(0);
    for (other, fault) in results {
        assert_eq!(other, items, "{document}");
        assert_eq!(format!("{fault:?}"), format!("{error:?}"), "{document}");
    }
    (items, error)
}

/// Without a declaration `:x` is `<#x>` at the same place. RDFLib 7.6.0 gives
/// the same IRIs, apart from those for a base with a fragment.
#[tokio::test]
async fn the_empty_prefix_without_a_declaration_follows_the_base() {
    let told = Some("http://ex.org/doc");
    let all = |iris: &[&str]| -> Vec<String> {
        iris.iter()
            .map(|base| format!("Written {{0}}: <{base}#s> <{base}#p> <{base}#o>"))
            .collect()
    };
    let (doc, x, y) = ("http://ex.org/doc", "http://a.org/x", "http://a.org/y");
    let [names, words] = [":s :p :o .", "s p o ."];
    for (document, base, expected) in [
        (format!("@base <{x}> . {names}"), told, all(&[x])),
        (format!("@base <{x}> . {names}"), None, all(&[x])),
        (format!("BASE <{x}> {names}"), None, all(&[x])),
        (format!("@base <{x}#f> . {names}"), None, all(&[x])),
        (
            format!("@base <{x}?q#f> . {names}"),
            None,
            all(&["http://a.org/x?q"]),
        ),
        (
            format!("{names} @base <{x}> . {names} @base <y> . {names}"),
            told,
            all(&[doc, x, y]),
        ),
        (
            format!("@keywords a . {words} @base <{x}> . {words} @base <y> . {words}"),
            told,
            all(&[doc, x, y]),
        ),
        (
            format!("@base <{x}> . @keywords a . {words}"),
            None,
            all(&[x]),
        ),
        (
            format!("@prefix : <{doc}#> . @base <{x}> . {names}"),
            None,
            all(&[doc]),
        ),
        (
            format!("@base <{x}> . {names} @prefix : <{doc}#> . {names} @base <y> . {names}"),
            None,
            all(&[x, doc, doc]),
        ),
    ] {
        let (items, error) = cut(&document, base).await;
        assert!(error.is_none(), "{document}: {error:?}");
        assert_eq!(items, expected, "{document}");
    }
    let (items, error) = cut(&format!("{names} @base <{x}> . {names}"), None).await;
    assert!(items.is_empty(), "no base is in force yet: {items:?}");
    assert!(matches!(error, Some(ReadError::Name(_))), "{error:?}");
    let document = format!("@base <{x}> . {names}");
    let mut reader = N3Reader::new(document.as_bytes(), LIMITS).with_implied_default_prefix(false);
    assert!(matches!(
        drain(&mut reader).await.1,
        Some(ReadError::Name(_))
    ));
}

/// A base that a formula declares stays in force after it, and so does what
/// the empty prefix stands for.
#[tokio::test]
async fn a_base_in_a_formula_stays_in_force_after_it() {
    let document = "{ :a :b <c> . @base <http://a.org/x> . :a :b <c> . } :p <o> . :s :p <o> .";
    let (items, error) = cut(document, Some("http://ex.org/doc")).await;
    assert!(error.is_none(), "{error:?}");
    let (doc, x) = ("http://ex.org/doc#", "http://a.org/x#");
    assert_eq!(
        items,
        [
            "start {1} in {0}".to_owned(),
            format!("Written {{1}}: <{doc}a> <{doc}b> <http://ex.org/c>"),
            format!("Written {{1}}: <{x}a> <{x}b> <http://a.org/c>"),
            "end {1}".to_owned(),
            format!("Written {{0}}: {{1}} <{x}p> <http://a.org/o>"),
            format!("Written {{0}}: <{x}s> <{x}p> <http://a.org/o>"),
        ]
    );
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

/// A document of the suite that uses the empty prefix between two bases and
/// declares it later. RDFLib 7.6.0 gives the same statements.
#[tokio::test]
async fn a_document_of_the_suite_uses_the_empty_prefix_between_bases() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/suite/N3Tests/cwm_syntax/base.n3"
    );
    let document = std::fs::read_to_string(path).unwrap();
    let (items, error) = cut(&document, Some("http://ex.org/doc")).await;
    assert!(error.is_none(), "{error:?}");
    let (e, d) = ("http://example.com", "http://example.com/path/DFFERENT/");
    assert_eq!(
        items,
        [
            format!("Written {{0}}: <{e}/a> <{e}/ontolgies#b> <{e}/foo/bar#baz>"),
            format!("Written {{0}}: <{d}a2> <{d}#b2> <{d}foo/bar#baz2>"),
            format!("Written {{0}}: <{d}d3> <{d}#b3> <{d}e3>"),
        ]
    );
}

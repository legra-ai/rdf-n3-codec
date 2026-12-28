//! What tokens tell of prefixes, relative IRIs, and texts that changed.

mod support;

use rdf_n3_codec::{
    MemoryBudget, N3Reader, N3TokenReader, Namespace, ReadError, RelativeIris, Spacing, TokenEnd,
    TokenKind,
};
use support::{LIMITS, Pieces, drain, iri, manifest::Manifest, random::Random};

/// Each token that has a namespace, and the error.
async fn names(document: &str, relative: RelativeIris) -> (Vec<String>, Option<ReadError>) {
    let mut results = Vec::new();
    for piece in [1, 3, 4096] {
        let mut reader = N3TokenReader::new(Pieces::of(document.as_bytes(), piece), LIMITS)
            .with_relative_iris(relative)
            .with_memory_budget(MemoryBudget::new(512))
            .unwrap();
        let mut told = Vec::new();
        let error = loop {
            match reader.lend_token().await {
                Ok(Some(token)) => match token.namespace() {
                    Some(Namespace::Absolute(iri)) => {
                        told.push(format!("{} <{}>", token.text(), iri.as_str()));
                    }
                    Some(Namespace::Relative(relative)) => told.push(format!(
                        "{} {}<{}>",
                        token.text(),
                        relative.bases(),
                        relative.reference()
                    )),
                    None if matches!(token.kind(), TokenKind::PrefixLabel { .. }) => {
                        told.push(format!("{} none", token.text()));
                    }
                    None => {}
                },
                Ok(None) => break None,
                Err(error) => break Some(error),
            }
        };
        results.push((told, error));
    }
    let (told, error) = results.pop().unwrap();
    for (other, _) in results {
        assert_eq!(other, told, "{document}");
    }
    (told, error)
}

#[tokio::test]
async fn a_declared_label_has_its_namespace_at_once() {
    for (document, expected) in [
        (
            "@prefix a: <urn:1:> . a:x a:y a:z .",
            vec![
                "a: <urn:1:>",
                "a:x <urn:1:>",
                "a:y <urn:1:>",
                "a:z <urn:1:>",
            ],
        ),
        (
            "@prefix a:# one\n # two\r\n\t<urn:\\u0031:> .",
            vec!["a: <urn:1:>"],
        ),
        (
            "PREFIX :<urn:1:>PREFIX :<urn:2:>",
            vec![": <urn:1:>", ": <urn:2:>"],
        ),
        (
            "@base <http://a/b/> . @prefix : <c#> . @base <d/> . @prefix e: <> .",
            vec![": <http://a/b/c#>", "e: <http://a/b/d/>"],
        ),
    ] {
        let (told, error) = names(document, RelativeIris::Refused).await;
        assert!(error.is_none(), "{document}: {error:?}");
        assert_eq!(told, expected);
    }
}

/// The label is lent without a namespace, and then the error comes where it
/// always came.
#[tokio::test]
async fn a_wrong_declaration_fails_after_its_label() {
    for document in [
        "@prefix a: .",
        "@prefix a: b:c .",
        "@prefix a:",
        "@prefix a: # c",
        "@prefix a: <urn:x",
        "@prefix a: <\\u12> .",
        "@prefix a: <relative> .",
        "@prefix a: <http://[> .",
    ] {
        let (told, error) = names(document, RelativeIris::Refused).await;
        assert_eq!(told, ["a: none"], "{document}");
        let expected = drain(&mut N3Reader::new(document.as_bytes(), LIMITS)).await;
        assert_eq!(format!("{error:?}"), format!("{:?}", expected.1));
    }
}

#[tokio::test]
async fn relative_iris_are_kept_as_written() {
    let document = "@prefix a: <\\u0023> . a:x <y> <../z> . @prefix b: <urn:b:> . b:x a:y :z .\n\
                    @base <data/> . a:x b:x :x . @prefix c: <#> . c:x a 1 .\n\
                    @base <http://e/> . a:x :x c:x . @prefix c: <#> . c:x a 1 .";
    let (told, error) = names(document, RelativeIris::Kept).await;
    assert!(error.is_none(), "{error:?}");
    assert_eq!(
        told,
        [
            "a: 0<#>",
            "a:x 0<#>",
            "b: <urn:b:>",
            "b:x <urn:b:>",
            "a:y 0<#>",
            ":z 0<#>",
            "a:x 0<#>",
            "b:x <urn:b:>",
            ":x 1<#>",
            "c: 1<#>",
            "c:x 1<#>",
            "a:x 0<#>",
            ":x <http://e/#>",
            "c:x 1<#>",
            "c: <http://e/#>",
            "c:x <http://e/#>",
        ]
    );
    let (_, error) = names("@prefix a: <#> .", RelativeIris::Refused).await;
    assert!(matches!(error, Some(ReadError::RelativeIri { .. })));
}

/// The empty prefix without a declaration has the namespace that `<#>` would
/// give it at that place.
#[tokio::test]
async fn an_undeclared_empty_prefix_follows_the_base() {
    use RelativeIris::{Kept, Refused};
    for (relative, document, expected) in [
        (
            Refused,
            "@base <http://a/x> . :s a 1 . @base <y#f> . :s a 1 . BASE <urn:z> :s a 1 .",
            vec![":s <http://a/x#>", ":s <http://a/y#>", ":s <urn:z#>"],
        ),
        (
            Refused,
            "@base <http://a/x> . @keywords a . s a 1 . @base <y> . s a 1 .",
            vec!["s <http://a/x#>", "s <http://a/y#>"],
        ),
        (
            Kept,
            ":s a 1 . @base <d/> . :s a 1 . @base <e/> . @keywords a . s a 1 .
             @base <http://a/x> . :s a 1 . s a 1 . @base <y> . :s a 1 .",
            vec![
                ":s 0<#>",
                ":s 1<#>",
                "s 2<#>",
                ":s <http://a/x#>",
                "s <http://a/x#>",
                ":s <http://a/y#>",
            ],
        ),
        (
            Kept,
            "@prefix : <n#> . @base <http://a/x> . :s a 1 . @prefix : <n#> . :s a 1 .",
            vec![": 0<n#>", ":s 0<n#>", ": <http://a/n#>", ":s <http://a/n#>"],
        ),
    ] {
        let (told, error) = names(document, relative).await;
        assert!(error.is_none(), "{document}: {error:?}");
        assert_eq!(told, expected, "{document}");
    }
}

/// A name with the empty prefix is the reference `<#…>` at that place, however
/// the document mixes bases, formulas and both ways to write a base.
#[tokio::test]
async fn an_undeclared_empty_prefix_is_the_same_as_a_fragment() {
    let mut random = Random::new(11);
    for _ in 0..500 {
        let (mut names, mut references) = (String::new(), String::new());
        let mut open = 0;
        for _ in 0..12 {
            let both = match random.below(6) {
                0 => {
                    let base = random.pick(&["http://b.example/x/y", "z#f", "../w", "?q", "/"]);
                    if random.below(2) == 0 {
                        format!("@base <{base}> .\n")
                    } else {
                        format!("BASE <{base}>\n")
                    }
                }
                1 => {
                    open += 1;
                    "{ ".to_owned()
                }
                2 if open > 0 => {
                    open -= 1;
                    "} a 1 .\n".to_owned()
                }
                _ => {
                    names += ":s :p :o .\n";
                    references += "<#s> <#p> <#o> .\n";
                    continue;
                }
            };
            names += &both;
            references += &both;
        }
        let end = "} a 1 . ".repeat(open);
        names += &end;
        references += &end;
        let mut results = Vec::new();
        for document in [&names, &references] {
            for piece in [1, 7, 4096] {
                let mut reader = N3Reader::new(Pieces::of(document.as_bytes(), piece), LIMITS)
                    .with_base(iri("http://a.example/d"));
                let (items, error) = drain(&mut reader).await;
                assert!(error.is_none(), "{document}: {error:?}");
                results.push(items);
            }
        }
        for other in &results[1..] {
            assert_eq!(*other, results[0], "{names}");
        }
    }
}

#[tokio::test]
async fn relative_iris_that_are_no_iris_are_still_refused() {
    for document in [
        "<http://[> a 1 .",
        "<a b> a 1 .",
        "@prefix a: <//[> .",
        "@prefix a: <#> . b:x a 1 .",
    ] {
        let (_, error) = names(document, RelativeIris::Kept).await;
        let mut reader = N3Reader::new(document.as_bytes(), LIMITS).with_base(iri("http://e/"));
        let expected = drain(&mut reader).await.1;
        assert!(expected.is_some());
        assert_eq!(format!("{error:?}"), format!("{expected:?}"));
    }
    let document = "@prefix a: <#> . :x a 1 .";
    let mut reader = N3TokenReader::new(document.as_bytes(), LIMITS)
        .with_relative_iris(RelativeIris::Kept)
        .with_implied_default_prefix(false);
    let error = loop {
        match reader.lend_token().await {
            Ok(token) => assert!(token.is_some()),
            Err(error) => break error,
        }
    };
    assert!(matches!(error, ReadError::Name(_)), "{error:?}");
}

/// Without its base, a document has the same tokens, and is refused if it is
/// with a base.
#[tokio::test]
async fn documents_of_the_suites_need_no_base() {
    let suite = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/suite/");
    let (mut accepted, mut refused) = (0, 0);
    for (directory, file) in [
        ("N3Tests/", "manifest-parser.ttl"),
        ("TurtleTests/", "manifest.ttl"),
    ] {
        let web = format!("https://w3c.github.io/N3/tests/{directory}");
        for test in Manifest::read(&format!("{suite}{directory}"), file, &web).tests {
            let mut with = N3TokenReader::new(test.action.as_slice(), LIMITS)
                .with_base(iri(&test.base))
                .with_relative_iris(RelativeIris::Kept);
            let mut without = N3TokenReader::new(test.action.as_slice(), LIMITS)
                .with_relative_iris(RelativeIris::Kept);
            loop {
                let one = with.lend_token().await;
                let other = without.lend_token().await;
                match (&one, &other) {
                    (Ok(Some(one)), Ok(Some(other))) => {
                        assert_eq!(one.text(), other.text(), "{}", test.name);
                        assert_eq!(one.role(), other.role(), "{}", test.name);
                        assert_eq!(one.namespace().is_some(), other.namespace().is_some());
                    }
                    (Ok(None), Ok(None)) => {
                        accepted += 1;
                        break;
                    }
                    _ => {
                        assert_eq!(format!("{one:?}"), format!("{other:?}"), "{}", test.name);
                        refused += 1;
                        break;
                    }
                }
            }
        }
    }
    assert_eq!((accepted, refused), (450, 77));
}

/// A program that changes tokens can ask for the space between the new ones.
#[test]
fn spacing_of_texts_that_changed() {
    use Spacing::{LineBreak, Optional, Required};
    for (one, other, expected) in [
        ("ex:a", "ex:b", Required),
        ("ex:a", ".", Optional),
        ("ex:a", ".5", Required),
        ("ex:", "<urn:a>", Optional),
        ("\u{e9}:a", "<urn:a>", Optional),
        ("<urn:a>", "\u{e9}:a", Optional),
        ("a", "\u{e9}:a", Required),
        ("_:a", "?x", Optional),
        ("?x", "_:a", Required),
        ("''", "'a'", Required),
        ("''", "\"a\"", Optional),
        ("\"\"", "\"\"", Required),
        ("''''''", "'a'", Optional),
        ("'a'", "'b'", Optional),
        ("\"a\"", "@en", Optional),
        ("@en", "a", Required),
        ("@en", ":a", Optional),
        ("@prefix", ":", Optional),
        ("1", "e:a", Required),
        ("1", "x:a", Optional),
        ("-1.5", "+2", Optional),
        (".5", ".", Optional),
        (".", "1", Required),
        (".", "?x", Optional),
        ("<=", ":a", Required),
        ("<-", "<urn:a>", Optional),
        ("<=>", ":a", Optional),
        ("=>", ":a", Optional),
        ("# a", "}", LineBreak),
        ("{", "}", Optional),
        ("^^", "ex:a", Optional),
    ] {
        let found = TokenEnd::of(one).spacing_before(other);
        assert_eq!(found, expected, "{one} {other}");
    }
}

//! The total of the prefixes in force and what they stand for.

mod support;

use std::num::NonZeroUsize;

use iri_rfc3987::Iri;
use rdf_n3_codec::{N3Reader, N3TokenReader, ReadError, ReadLimits, RelativeIris};
use support::{LIMITS, Pieces};

const DEFAULT: usize = N3Reader::<&[u8]>::DEFAULT_NAMESPACE_LIMIT;

fn limits(prefixes: usize) -> ReadLimits {
    ReadLimits {
        token_bytes: NonZeroUsize::new(1 << 16).unwrap(),
        prefixes,
    }
}

type Outcome = (Result<(), ReadError>, Option<u64>);

/// What both readers say about `document`, and where. It arrives as a whole.
async fn outcomes(document: &str, limit: usize) -> [Outcome; 2] {
    outcomes_of(document, usize::MAX, limit).await
}

/// The same for a document that arrives in pieces of `size` bytes.
async fn outcomes_of(document: &str, size: usize, limit: usize) -> [Outcome; 2] {
    let pieces = || Pieces::of(document.as_bytes(), size);
    let mut items = N3Reader::new(pieces(), limits(20_000)).with_namespace_limit(limit);
    let mut tokens = N3TokenReader::new(pieces(), limits(20_000)).with_namespace_limit(limit);
    let of_items = loop {
        match items.lend_item().await {
            Ok(Some(_)) => {}
            Ok(None) => break Ok(()),
            Err(error) => break Err(error),
        }
    };
    let of_tokens = loop {
        match tokens.lend_token().await {
            Ok(Some(_)) => {}
            Ok(None) => break Ok(()),
            Err(error) => break Err(error),
        }
    };
    [
        (of_items, items.error_position().map(|it| it.byte_offset())),
        (
            of_tokens,
            tokens.error_position().map(|it| it.byte_offset()),
        ),
    ]
}

async fn fits(document: &str, limit: usize) {
    for (result, _) in outcomes(document, limit).await {
        result.unwrap_or_else(|error| panic!("{limit} bytes for {document}: {error}"));
    }
}

/// `document` fits in `limit` bytes and not in one less, where `at` is the
/// reference that is too much.
async fn takes(document: &str, limit: usize, at: &str) {
    fits(document, limit).await;
    for (result, place) in outcomes(document, limit - 1).await {
        let error = result.unwrap_err();
        assert!(
            matches!(error, ReadError::NamespaceLimit { limit: given } if given == limit - 1),
            "{document}: {error:?}"
        );
        assert!(error.is_limit());
        assert_eq!(place, document.rfind(at).map(|at| at as u64), "{document}");
    }
}

#[tokio::test]
async fn labels_and_namespaces_count_as_they_are_resolved() {
    takes(
        "@prefix a: <urn:1> . PREFIX : <urn:2> PREFIX long: <urn:3>",
        20,
        "<urn:3>",
    )
    .await;
    for (reference, resolved) in [
        ("", "http://e.org/a/b?q"),
        ("#x", "http://e.org/a/b?q#x"),
        ("../c/", "http://e.org/c/"),
        ("\\u0063", "http://e.org/a/c"),
        ("urn:c", "urn:c"),
    ] {
        let document = format!("BASE <http://e.org/a/b?q#f> PREFIX p: <{reference}> p:s p:p p:o .");
        takes(&document, 1 + resolved.len(), &format!("<{reference}>")).await;
    }
}

/// A declaration that is read more than once counts once.
#[tokio::test]
async fn declarations_byte_by_byte_count_the_same() {
    let document = "@prefix a: <urn:1> . BASE <http://e.org/> PREFIX b: <c/> \
                    PREFIX a: <urn:23> @prefix b: <d/e> . a:s a:p b:o .";
    let total = "a".len() + "urn:23".len() + "b".len() + "http://e.org/d/e".len();
    for (limit, fits) in [(total, true), (total - 1, false)] {
        let whole = outcomes(document, limit).await;
        for ((result, place), of_whole) in outcomes_of(document, 1, limit).await.iter().zip(&whole)
        {
            assert_eq!(result.is_ok(), fits, "{result:?}");
            assert_eq!(format!("{result:?}"), format!("{:?}", of_whole.0));
            assert_eq!(*place, of_whole.1);
        }
    }
}

#[tokio::test]
async fn a_prefix_declared_again_makes_room() {
    let one = "PREFIX p: <urn:12345> ";
    fits(&one.repeat(100), 10).await;
    fits(&format!("{one} PREFIX p: <urn:1> {one} p:s p:p p:o ."), 10).await;
    takes(
        &format!("PREFIX p: <urn:1> PREFIX q: <u:> {one}"),
        13,
        "<urn:12345>",
    )
    .await;
}

/// A prefix that is declared in a formula stays in force after it.
#[tokio::test]
async fn prefixes_of_formulas_count_on() {
    let document =
        "{ @prefix a: <urn:a> . a:s a:p a:o } a:p { @prefix b: <urn:b> . b:s b:p b:o } .";
    takes(document, 12, "<urn:b>").await;
}

/// What is kept as it is written counts so.
#[tokio::test]
async fn relative_namespaces_without_a_base_count_as_written() {
    let document = "@prefix a: <b/c> . a:s a:p a:o .";
    for (limit, fits) in [(4, true), (3, false)] {
        let mut reader = N3TokenReader::new(document.as_bytes(), LIMITS)
            .with_relative_iris(RelativeIris::Kept)
            .with_namespace_limit(limit);
        let result = loop {
            match reader.lend_token().await {
                Ok(Some(_)) => {}
                Ok(None) => break Ok(()),
                Err(error) => break Err(error),
            }
        };
        match result {
            Ok(()) => assert!(fits),
            Err(error) => assert!(!fits && error.is_limit(), "{error}"),
        }
    }
}

#[tokio::test]
async fn the_default_leaves_room_for_thousands_of_prefixes() {
    assert_eq!(DEFAULT, 4 << 20);
    let base = format!("http://e.org/{}/", "x".repeat(4_000));
    let each = "a0000".len() + base.len() + "0000/".len();
    for (count, fits) in [(DEFAULT / each, true), (DEFAULT / each + 1, false)] {
        let document: String = (0..count)
            .map(|number| format!("PREFIX a{number:04}: <{number:04}/>\n"))
            .collect();
        let base = Iri::parse_owned(base.clone()).unwrap();
        let mut reader = N3Reader::new(document.as_bytes(), limits(20_000)).with_base(base);
        match reader.lend_item().await {
            Ok(item) => assert!(fits && item.is_none()),
            Err(error) => {
                assert!(!fits && matches!(error, ReadError::NamespaceLimit { limit: DEFAULT }));
            }
        }
    }
}

#[tokio::test]
async fn faults_are_no_limits() {
    for document in ["a:b a:c a:d .", "<urn:a> <urn:b> .", "<a> <b> <c> ."] {
        let mut reader = N3Reader::new(document.as_bytes(), LIMITS);
        assert!(!reader.lend_item().await.unwrap_err().is_limit());
    }
}

/// Both readers with a limit of `most` bytes for an IRI that is longer than
/// what is written, and one of 1 MiB for a token.
async fn resolves(document: &str, most: usize) -> [Result<(), ReadError>; 2] {
    let limits = ReadLimits {
        token_bytes: NonZeroUsize::new(1 << 20).unwrap(),
        prefixes: 10,
    };
    let mut items = N3Reader::new(document.as_bytes(), limits).with_resolved_iri_limit(most);
    let mut tokens = N3TokenReader::new(document.as_bytes(), limits).with_resolved_iri_limit(most);
    let of_items = loop {
        match items.lend_item().await {
            Ok(Some(_)) => {}
            Ok(None) => break Ok(()),
            Err(error) => break Err(error),
        }
    };
    let of_tokens = loop {
        match tokens.lend_token().await {
            Ok(Some(_)) => {}
            Ok(None) => break Ok(()),
            Err(error) => break Err(error),
        }
    };
    [of_items, of_tokens]
}

#[tokio::test]
async fn an_iri_that_a_prefix_or_the_base_makes_longer_has_its_own_limit() {
    const MOST: usize = 64 << 10;
    // `made` bytes from a prefix, the base, an escape beside a prefix, and a
    // namespace that is relative itself.
    for (start, end) in [
        ("PREFIX p: <urn:12345678> p:", " <urn:p> 1 ."),
        ("BASE <http://e.org/12/> <", "> <urn:p> 1 ."),
        ("PREFIX p: <urn:12345678> p:\\~", " <urn:p> 1 ."),
        ("BASE <http://e.org/12/> PREFIX p: <", ">"),
    ] {
        let added =
            if start.contains("urn:1") { 12 } else { 16 } + usize::from(start.contains('~'));
        for (made, fits) in [(MOST, true), (MOST + 1, false)] {
            let document = format!("{start}{}{end}", "x".repeat(made - added));
            for result in resolves(&document, MOST).await {
                match result {
                    Ok(()) => assert!(fits, "{start}: {made}"),
                    Err(ReadError::TokenLimit { limit: MOST }) => assert!(!fits, "{start}: {made}"),
                    Err(error) => panic!("{start}: {error}"),
                }
            }
        }
    }
    // Written in full, also as a namespace, a base and a datatype.
    let long = format!("urn:{}", "x".repeat(100 << 10));
    for document in [
        format!("<{long}> <{long}> <{long}> ."),
        format!("PREFIX p: <{long}> BASE <{long}> <urn:a> <urn:b> \"\"^^<{long}> ."),
        // The base is there and adds nothing.
        format!("BASE <http://e.org/> <{long}> <urn:b> 1 ."),
    ] {
        for result in resolves(&document, MOST).await {
            result.unwrap();
        }
    }
    // A base above the limit is read for no relative reference, also not for
    // one that leaves nearly all of it out. Without the setting it is.
    let base = format!("BASE <http://e.org/{}>", "x".repeat(100 << 10));
    let short = format!("{base} <//e.org/a> <urn:b> 1 .");
    for result in resolves(&short, MOST).await {
        let error = result.unwrap_err();
        assert!(matches!(error, ReadError::BaseLimit { limit: MOST }));
        assert!(error.is_limit());
        assert!(
            error.to_string().len() < 100,
            "without the text of the base"
        );
    }
    for result in resolves(&short, 1 << 20).await {
        result.unwrap();
    }
    for result in resolves(&format!("{base} <urn:a> <urn:b> 1 ."), MOST).await {
        result.unwrap();
    }
    // Any name of such a namespace is longer than it is written.
    let document = format!("PREFIX p: <{long}> p:a <urn:b> 1 .");
    for result in resolves(&document, MOST).await {
        assert!(matches!(result, Err(ReadError::TokenLimit { limit: MOST })));
    }
}

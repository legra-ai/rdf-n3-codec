//! Invalid documents and limits.

mod support;

use std::num::NonZeroUsize;

use rdf_n3_codec::{Dialect, Item, MemoryBudget, N3Reader, N3TokenReader, ReadError, ReadLimits};
use support::{LIMITS, drain, error};

#[tokio::test]
async fn invalid_documents_are_refused() {
    for body in [
        ":a :b .",
        ":a :b :c",
        ":a",
        ":a :b :c, .",
        ":a :b :c : d .",
        ":a ; :b :c .",
        ":a :b :c } .",
        "{ :a :b :c",
        "{ :a :b :c ] :d :e .",
        "[ :a :b } :c :d .",
        "( :a :b .",
        ". ",
        ":a is :b :c .",
        ":a is :b of .",
        "[ id :a ] .",
        "[ id _:a :b :c ] .",
        "[ ; :b :c ] .",
        ":a! .",
        "^:a :b :c .",
        ":a :b \"x\"^^\"y\" .",
        ":a :b \"x\"^^<http://www.w3.org/1999/02/22-rdf-syntax-ns#langString> .",
        ":a :b \"x\"@toolongsubtag .",
        ":a :b \"\\q\" .",
        ":a :b \"\\uD800\" .",
        ":a :b <x y> .",
        ":a :b <urn:\\n> .",
        "@prefix a:b <urn:x> .",
        "@prefix a: <urn:x>",
        "@prefix a: <urn:x> :a :b :c .",
        "@forAll .",
        "@forAll ?x .",
        "@keywords this . this :a :b .",
        "@unknown .",
        "a :b :c .",
        ":a :b :c.5 :d :e .",
        ":a :b :c <=",
        "x:a :b :c .",
        ":a :b <<( :c :d )>> .",
        ":a :b <<( :c :d :e >> .",
        ":a :b << :c :d :e )>> .",
        ":a :b <<( :c :d :e ~ :r )>> .",
        ":a :b <<( :c :d << :e :f :g >> )>> .",
        ":a :b <<( :c :d ( 1 ) )>> .",
        ":a :b <<( :c :d () )>> .",
        ":a :b <<( :c :d { } )>> .",
        ":a :b <<( :c :d [ :e 1 ] )>> .",
        ":a :b <<( :c :d [ id :e ] )>> .",
        ":a :b <<( :c :d :e!:f )>> .",
        ":a :b << :c :d :e ~ :r ~ :s >> .",
        ":a :b << :c :d :e ~ :r {| :f 1 |} >> .",
        ":a :b << :c :d :e ~ () >> .",
        ":a :b << :c :d :e ~ \"x\" >> .",
        ":a :b << :c :d :e ~ [ :f 1 ] >> .",
        ":a :b <<>> .",
        ":a :b << :c :d :e, :f >> .",
        ":a :b :c {| |} .",
        ":a :b :c {| :d 1 } .",
        ":a :b :c {| :d 1 .",
        ":a :b :c {| :d 1 . |} .",
        ":a :b :c { :d :e 1 } .",
        ":a :b :c ~ \"x\" .",
        ":a :b :c ~ :r!:s .",
        ":a ~ :r :b :c .",
        ":a {| :d 1 |} :b :c .",
        "( 1 ~ :r ) .",
        ":a :b :c |} .",
        ":a :b \"x\"@en--up .",
        ":a :b \"x\"@en-- .",
        ":a :b \"x\"@en--LTR .",
        "VERSION 1.2",
        "VERSION \"\\q\"",
        "VERSION \"\"\"1.2\"\"\"",
        "@version \"1.2\"",
    ] {
        let document = format!("@prefix : <urn:e:> . {body}");
        let error = error(&document).await;
        assert!(
            !matches!(error, ReadError::Stopped | ReadError::Io(_)),
            "{body}: {error:?}"
        );
    }
}

#[tokio::test]
async fn syntax_of_rdf_1_2_is_named() {
    for body in [
        "<urn:a> <urn:b> <<( <urn:c> <urn:d> <urn:e> )>> .",
        "<urn:a> <urn:b> << <urn:c> <urn:d> <urn:e> >> .",
        "<urn:a> <urn:b> <urn:c> ~ <urn:d> .",
        "<urn:a> <urn:b> <urn:c> {| <urn:d> <urn:e> |} .",
        "<urn:a> <urn:b> \"x\"@en--ltr .",
        "VERSION \"1.2\"",
        "@version \"1.2\" .",
    ] {
        let mut reader = N3Reader::new(body.as_bytes(), LIMITS);
        assert!(drain(&mut reader).await.1.is_none(), "{body}");
        let mut reader = N3Reader::new(body.as_bytes(), LIMITS).with_dialect(Dialect::Current);
        let error = drain(&mut reader).await.1;
        assert!(matches!(error, Some(ReadError::Unsupported(_))), "{body}");
    }
}

#[tokio::test]
async fn an_error_has_a_place_and_stops_the_reader() {
    let document =
        "<urn:a> <urn:b> <urn:c> .\n# \u{e9}\n  <urn:a> <urn:b> x .\n<urn:a> <urn:b> 1 .";
    let mut reader = N3Reader::new(document.as_bytes(), LIMITS);
    let (items, error) = drain(&mut reader).await;
    assert_eq!(items.len(), 1);
    assert!(
        matches!(error, Some(ReadError::Syntax("a term"))),
        "{error:?}"
    );
    let place = reader.error_position().unwrap();
    assert_eq!(place.byte_offset(), document.find("x .").unwrap() as u64);
    assert_eq!(place.line().get(), 3);
    assert!(matches!(reader.lend_item().await, Err(ReadError::Stopped)));
    assert_eq!(reader.error_position(), Some(place));
}

#[tokio::test]
async fn a_relative_iri_needs_a_base() {
    let ReadError::RelativeIri { reference } = error("<a> <urn:b> <urn:c> .").await else {
        panic!("a relative IRI");
    };
    assert_eq!(&*reference, "a");
}

fn limits(token_bytes: usize, prefixes: usize) -> ReadLimits {
    ReadLimits {
        token_bytes: NonZeroUsize::new(token_bytes).unwrap(),
        prefixes,
    }
}

#[tokio::test]
async fn tokens_are_limited() {
    // 98 characters and two quotes, in a document of many buffers.
    let fits = format!("<urn:a> <urn:b> \"{}\" .\n", "x".repeat(98)).repeat(200);
    let long = format!("{fits}<urn:a> <urn:b> \"{}\" .", "x".repeat(99));
    let endless = format!("{fits}<urn:a> <urn:b> \"{}", "x".repeat(1 << 20));
    let read = async |document: &str| {
        let mut reader = N3Reader::new(document.as_bytes(), limits(100, 1));
        let (items, error) = drain(&mut reader).await;
        assert_eq!(items.len(), 200);
        error
    };
    assert!(read(&fits).await.is_none());
    for document in [long, endless] {
        let error = read(&document).await;
        assert!(
            matches!(error, Some(ReadError::TokenLimit { limit: 100 })),
            "{error:?}"
        );
    }
    // Also an IRI that is longer than its name.
    let document = format!(
        "@prefix : <urn:{}> . :{} :b :c .",
        "n".repeat(80),
        "l".repeat(80)
    );
    let mut reader = N3Reader::new(document.as_bytes(), limits(100, 1));
    assert!(matches!(
        reader.lend_item().await,
        Err(ReadError::TokenLimit { limit: 100 })
    ));
}

#[tokio::test]
async fn prefixes_are_limited() {
    let document = "@prefix a: <urn:a> . @prefix a: <urn:b> . @prefix b: <urn:b> .";
    let mut reader = N3Reader::new(document.as_bytes(), limits(100, 1));
    let error = reader.lend_item().await.unwrap_err();
    assert!(
        matches!(error, ReadError::PrefixLimit { limit: 1 }),
        "{error:?}"
    );
}

#[tokio::test]
async fn quantified_names_are_limited() {
    let document = "{ @forAll <urn:a>, <urn:b> } . { @forAll <urn:a>, <urn:b> } .
        { @forAll <urn:a>, <urn:b> . { @forAll <urn:a> } } .";
    let document = document
        .replace("<urn:b> }", "<urn:b> . }")
        .replace("<urn:a> }", "<urn:a> . }");
    let mut reader = N3Reader::new(document.as_bytes(), LIMITS).with_quantifier_limit(2);
    let (items, error) = drain(&mut reader).await;
    assert!(
        matches!(error, Some(ReadError::QuantifierLimit { limit: 2 })),
        "{error:?}"
    );
    // Two formulas with four items each, then the start, two names and a start.
    assert_eq!(items.len(), 12);
}

#[tokio::test]
async fn held_text_is_limited() {
    // Each level holds a subject and a predicate of 100,000 bytes.
    let name = "x".repeat(100_000);
    let document = format!("<urn:{name}> <urn:{name}> {{").repeat(1_000);
    let mut reader = N3Reader::new(document.as_bytes(), limits(200_000, 0));
    let (items, error) = drain(&mut reader).await;
    assert!(
        matches!(error, Some(ReadError::HeldTextLimit { limit: 6_400_000 })),
        "{error:?}"
    );
    assert_eq!(items.len(), 31);
}

#[tokio::test]
async fn the_limit_on_held_text_can_be_chosen() {
    let held = |bytes| NonZeroUsize::new(bytes).unwrap();
    // Two open statements hold `urn:s` and `urn:p` each: 20 bytes. The object
    // makes 25.
    let document = "<urn:s> <urn:p> { <urn:s> <urn:p> <urn:o> } .";
    for (limit, refused) in [(25, false), (24, true)] {
        let mut reader =
            N3Reader::new(document.as_bytes(), LIMITS).with_held_text_limit(held(limit));
        let (_, error) = drain(&mut reader).await;
        match error {
            None => assert!(!refused, "{limit}"),
            Some(ReadError::HeldTextLimit { limit: told }) => {
                assert!(refused, "{limit}");
                assert_eq!(told, limit);
                assert!(reader.error_position().is_some());
            }
            Some(error) => panic!("{error:?}"),
        }

        let mut reader =
            N3TokenReader::new(document.as_bytes(), LIMITS).with_held_text_limit(held(limit));
        let error = loop {
            match reader.lend_token().await {
                Ok(Some(_)) => {}
                Ok(None) => break None,
                Err(error) => break Some(error),
            }
        };
        assert_eq!(
            matches!(error, Some(ReadError::HeldTextLimit { .. })),
            refused,
            "{limit}: {error:?}"
        );
    }
}

/// The limit is on what is open at once, not on the document.
#[tokio::test]
async fn statements_that_ended_hold_no_text() {
    let document = "<urn:s> <urn:p> { <urn:s> <urn:p> <urn:o> } .\n".repeat(1_000);
    let mut reader = N3Reader::new(document.as_bytes(), LIMITS)
        .with_held_text_limit(NonZeroUsize::new(25).unwrap());
    let (items, error) = drain(&mut reader).await;
    assert!(error.is_none(), "{error:?}");
    assert_eq!(items.len(), 4_000);
}

#[tokio::test]
async fn the_chosen_limit_holds_for_quantified_names() {
    let mut reader = N3Reader::new("@forAll <urn:a>, <urn:b> .".as_bytes(), LIMITS)
        .with_held_text_limit(NonZeroUsize::new(9).unwrap());
    let (items, error) = drain(&mut reader).await;
    assert!(
        matches!(error, Some(ReadError::HeldTextLimit { limit: 9 })),
        "{error:?}"
    );
    assert_eq!(items.len(), 1);
}

#[tokio::test]
async fn unknown_keywords_are_limited() {
    let words: Vec<String> = (0..100).map(|n| format!("w{n}")).collect();
    let error = error(&format!("@keywords {} .", words.join(", "))).await;
    assert!(
        matches!(error, ReadError::KeywordLimit { limit: 64 }),
        "{error:?}"
    );
}

#[test]
fn a_memory_budget_has_a_minimum() {
    let budget = |bytes| {
        N3Reader::new(&b""[..], LIMITS)
            .with_memory_budget(MemoryBudget::new(bytes))
            .is_ok()
    };
    assert!(budget(512));
    assert!(!budget(511));
}

#[tokio::test]
async fn a_statement_arrives_before_the_input_goes_on() {
    use tokio::io::AsyncWriteExt as _;
    let (mut writer, input) = tokio::io::duplex(1024);
    let mut reader = N3Reader::new(input, LIMITS);
    writer
        .write_all(b"<urn:a> <urn:b> { <urn:c> <urn:d> \"e\" .")
        .await
        .unwrap();
    assert!(matches!(
        reader.lend_item().await,
        Ok(Some(Item::FormulaStart { .. }))
    ));
    assert!(matches!(
        reader.lend_item().await,
        Ok(Some(Item::Statement(_)))
    ));
    // Nothing more is known. Giving up on the pull loses nothing.
    let waited = tokio::time::timeout(std::time::Duration::from_millis(5), reader.lend_item());
    assert!(waited.await.is_err());
    writer.write_all(b"} .").await.unwrap();
    assert!(matches!(
        reader.lend_item().await,
        Ok(Some(Item::FormulaEnd { .. }))
    ));
    assert!(matches!(
        reader.lend_item().await,
        Ok(Some(Item::Statement(_)))
    ));
    drop(writer);
    assert!(matches!(reader.lend_item().await, Ok(None)));
    assert!(matches!(reader.lend_item().await, Ok(None)));
}

/// The error shows the name as it is expanded, without its escapes.
#[tokio::test]
async fn a_name_that_makes_no_iri_is_shown_expanded() {
    let expanded = "\"http://ex.org/doc#zzz_%_zzz\"";
    for document in [
        "@prefix : <http://ex.org/doc#> . :zzz_\\%_zzz a 1 .",
        "@prefix e: <http://ex.org/doc#> . 1 a e:zzz\\_\\%_zzz .",
        "@base <http://ex.org/doc> . :zzz_\\%_zzz a 1 .",
    ] {
        let error = error(document).await;
        assert!(matches!(error, ReadError::Name(_)), "{error:?}");
        assert!(error.to_string().contains(expanded), "{error}");
    }
}

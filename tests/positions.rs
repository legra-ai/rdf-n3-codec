//! Where items are written.

mod support;

use rdf_n3_codec::{Item, MemoryBudget, N3Reader, StatementOrigin};
use support::{LIMITS, Pieces};

/// Each item as a word, with the line and the text at its position.
async fn places(document: &str, piece: usize) -> Vec<(&'static str, u64, String)> {
    let input = Pieces::of(document.as_bytes(), piece);
    let mut reader = N3Reader::new(input, LIMITS)
        .with_memory_budget(MemoryBudget::new(512))
        .unwrap()
        .with_item_positions();
    assert_eq!(reader.item_position(), None);
    let mut places = Vec::new();
    while let Some(item) = reader.lend_item().await.unwrap() {
        let word = match item {
            Item::FormulaStart { .. } => "open",
            Item::FormulaEnd { .. } => "close",
            Item::Quantifier(_) => "quantifier",
            Item::Statement(statement) => match statement.origin {
                StatementOrigin::Written => "written",
                StatementOrigin::List => "list",
                StatementOrigin::Path => "path",
                StatementOrigin::Reification => "reified",
            },
        };
        let position = reader.item_position().unwrap();
        let start = usize::try_from(position.byte_offset()).unwrap();
        let before = document[..start].bytes().filter(|byte| *byte == b'\n');
        assert_eq!(position.line().get(), before.count() as u64 + 1);
        let text = document[start..].split_whitespace().next().unwrap();
        places.push((word, position.line().get(), text.to_owned()));
    }
    assert_eq!(reader.item_position(), None);
    places
}

async fn check(document: &str, expected: &[(&str, u64, &str)]) {
    for piece in [1, 7, 4096] {
        let places = places(document, piece).await;
        let places: Vec<_> = places
            .iter()
            .map(|(word, line, text)| (*word, *line, text.as_str()))
            .collect();
        assert_eq!(places, expected, "in pieces of {piece}");
    }
}

#[tokio::test]
async fn a_statement_is_where_its_verb_is() {
    let document = "@prefix : <urn:e:> .\n:s\n :p :o ,\n :o2 ;\n is :q of :o ;\n <- :r :o ;\n a :c .\n\
                    [ :n 1 ] = 2 .";
    check(
        document,
        &[
            ("written", 3, ":p"),
            ("written", 3, ":p"),
            ("written", 5, "is"),
            ("written", 6, "<-"),
            ("written", 7, "a"),
            ("written", 8, ":n"),
            ("written", 8, "="),
        ],
    )
    .await;
}

#[tokio::test]
async fn formulas_are_where_their_braces_are() {
    let document = "@prefix : <urn:e:> .\n{ ?x :p {\n } .\n ?x :q 1\n}\n=>\n{ } .";
    check(
        document,
        &[
            ("open", 2, "{"),
            ("open", 2, "{"),
            ("close", 3, "}"),
            ("written", 2, ":p"),
            ("written", 4, ":q"),
            ("close", 5, "}"),
            ("open", 7, "{"),
            ("close", 7, "}"),
            ("written", 6, "=>"),
        ],
    )
    .await;
}

#[tokio::test]
async fn lists_paths_and_names_have_places_of_their_own() {
    let document = "@prefix : <urn:e:> .\n@forAll :x ,\n :y .\n\
                    :s :p\n ! :q\n ^ ( 1\n ( 2 ) ) :o .";
    check(
        document,
        &[
            ("quantifier", 2, ":x"),
            ("quantifier", 3, ":y"),
            ("path", 5, "!"),
            ("list", 6, "("),
            ("list", 6, "("),
            ("list", 7, "("),
            ("list", 7, "("),
            ("list", 6, "("),
            ("list", 6, "("),
            ("path", 6, "^"),
            ("written", 4, ":p"),
        ],
    )
    .await;
}

#[tokio::test]
async fn reifications_are_where_their_syntax_is() {
    let document = "@prefix : <urn:e:> .\n<< :s :p\n :o\n ~ :r >> :q <<\n :s :p 1 >>\n ~\n :n\n \
                    {|\n :q 2 |}\n {| :q 3 |} , 4 .";
    check(
        document,
        &[
            ("reified", 4, "~"),
            ("reified", 4, "<<"),
            ("written", 4, ":q"),
            ("reified", 6, "~"),
            ("written", 9, ":q"),
            ("reified", 10, "{|"),
            ("written", 10, ":q"),
            ("written", 4, ":q"),
        ],
    )
    .await;
}

#[tokio::test]
async fn places_hold_in_a_long_document_with_a_small_buffer() {
    let mut document = "@prefix : <urn:e:> .\n".to_owned();
    for _ in 0..500 {
        document.push_str("# a comment\n:s :p \"\"\"two\nlines\"\"\" ,\n\n { :a :b :c } .\n");
    }
    let places = places(&document, 100).await;
    assert_eq!(places.len(), 500 * 5);
    let written = places.iter().filter(|place| place.0 == "written");
    assert_eq!(written.clone().count(), 500 * 3);
    assert!(
        written
            .clone()
            .all(|place| [":p", ":b"].contains(&&*place.2))
    );
}

#[tokio::test]
async fn a_reader_that_was_not_asked_knows_no_places() {
    let mut reader = N3Reader::new(&b"<urn:a> <urn:b> { } . <urn:a> ."[..], LIMITS);
    while reader.lend_item().await.unwrap().is_some() {
        assert_eq!(reader.item_position(), None);
    }
}

#[tokio::test]
async fn an_error_leaves_no_item_position() {
    let mut reader =
        N3Reader::new(&b"<urn:a> <urn:b> 1 .\n<urn:a> . ]"[..], LIMITS).with_item_positions();
    reader.lend_item().await.unwrap().unwrap();
    assert!(reader.item_position().is_some());
    reader.lend_item().await.unwrap_err();
    assert_eq!(reader.item_position(), None);
    assert_eq!(reader.error_position().unwrap().line().get(), 2);
}

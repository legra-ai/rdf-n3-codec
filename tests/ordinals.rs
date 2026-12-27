//! Which statement of the document an item is written in.

mod support;

use std::collections::{HashMap, HashSet};

use rdf_n3_codec::{BlankNodeOrigin, Item, N3Reader, ReadError, StatementOrdinal, Term};
use support::{LIMITS, Pieces, drain};

/// The number for each item, `None` for one that is in no statement.
async fn ordinals(document: &str, piece: usize) -> Vec<Option<u64>> {
    let mut reader = N3Reader::new(Pieces::of(document.as_bytes(), piece), LIMITS);
    assert_eq!(reader.statement_ordinal(), None);
    let mut ordinals = Vec::new();
    while reader.lend_item().await.unwrap().is_some() {
        ordinals.push(reader.statement_ordinal().map(StatementOrdinal::get));
    }
    assert_eq!(reader.statement_ordinal(), None);
    ordinals
}

async fn check(document: &str, expected: &[u64]) {
    let expected: Vec<_> = expected.iter().copied().map(Some).collect();
    for piece in [1, 7, 4096] {
        assert_eq!(ordinals(document, piece).await, expected, "{document}");
    }
}

#[tokio::test]
async fn statements_count_and_directives_do_not() {
    check(
        "@prefix : <urn:e:> . :a :p :b . PREFIX x: <urn:x:> :a :p :b , :c ; :q :d . \
         @base <urn:b:> . :a :p :b .",
        &[0, 1, 1, 1, 2],
    )
    .await;
}

#[tokio::test]
async fn all_that_a_statement_contains_has_its_number() {
    let prefix = "@prefix : <urn:e:> .\n";
    for (statement, items) in [
        ("[ :p [ :q :o ] ] :r :s .", 3),
        ("( 1 2 ) :p () .", 5),
        (":a!:b^:c :p :o .", 3),
        ("<< :a :b :c >> :p :o .", 2),
        (":a :b :c {| :d :e |} .", 3),
        (":a :b <<( :c :d :e )>> .", 1),
        // Two formulas with two statements each, and what they are in.
        ("{ :a :b :c . :a :b :d } => { :a :b :c . :a :b :d . } .", 9),
        ("{ { :a :b :c } :p :o . :d :e :f } :q :r .", 8),
    ] {
        let document = format!("{prefix}{statement}\n{statement}");
        let expected: Vec<u64> = [0, 1]
            .into_iter()
            .flat_map(|ordinal| std::iter::repeat_n(ordinal, items))
            .collect();
        check(&document, &expected).await;
    }
}

#[tokio::test]
async fn a_statement_without_items_leaves_a_gap() {
    check("@prefix : <urn:e:> . :a :p :b . :c . :a :p :b .", &[0, 2]).await;
}

#[tokio::test]
async fn a_name_quantified_for_the_document_is_in_no_statement() {
    let document = "@prefix : <urn:e:> . @forAll :x , :y . :x :p :y . @forSome :z . \
                    { @forAll :v . :v :p :z } :q :r .";
    for piece in [1, 4096] {
        assert_eq!(
            ordinals(document, piece).await,
            [
                None,
                None,
                Some(0),
                None,
                Some(1),
                Some(1),
                Some(1),
                Some(1),
                Some(1)
            ]
        );
    }
}

#[tokio::test]
async fn there_is_none_after_an_error() {
    let mut reader = N3Reader::new("<urn:a> <urn:b> <urn:c> . <urn:a> .  }".as_bytes(), LIMITS);
    let (items, error) = drain(&mut reader).await;
    assert_eq!(items.len(), 1);
    assert!(matches!(error, Some(ReadError::Syntax(_))), "{error:?}");
    assert_eq!(reader.statement_ordinal(), None);
}

/// What the documentation promises: no later statement has a blank node
/// without a label, or a formula, of an earlier one.
#[tokio::test]
async fn unlabelled_nodes_and_formulas_do_not_come_again() {
    let document = "@prefix : <urn:e:> .
        [ :p [] , ( [] _:l ) ] :q { [ :p _:l ] :q { [] :p [] } } .
        _:l :p [] ; :q { :a :b [] } , ( { [] :p () } ) .
        << [] :p [] >> :q [] {| :r [] |} .
        []!:p :q _:l .";
    let mut reader = N3Reader::new(document.as_bytes(), LIMITS);
    // The nodes of the statement being read, and the last ordinal of each.
    let mut last: HashMap<String, u64> = HashMap::new();
    let mut statements = HashSet::new();
    loop {
        let mut found = Vec::new();
        match reader.lend_item().await.unwrap() {
            None => break,
            Some(Item::FormulaStart { formula, .. } | Item::FormulaEnd { formula }) => {
                found.push(format!("formula {formula}"));
            }
            Some(Item::Quantifier(_)) => {}
            Some(Item::Statement(statement)) => {
                for term in [statement.subject, statement.predicate, statement.object] {
                    collect(&term, &mut found);
                }
            }
        }
        let ordinal = reader.statement_ordinal().unwrap().get();
        statements.insert(ordinal);
        for node in found {
            let before = last.insert(node.clone(), ordinal);
            assert!(before.is_none_or(|before| before == ordinal), "{node}");
        }
    }
    assert_eq!(statements.len(), 4);
    assert!(last.len() > 15, "{last:?}");
}

fn collect(term: &Term<'_>, found: &mut Vec<String>) {
    match term {
        Term::BlankNode(node) if node.origin() != BlankNodeOrigin::Labelled => {
            found.push(node.label().to_string());
        }
        Term::Formula(formula) => found.push(format!("formula {formula}")),
        Term::Triple(triple) => {
            for term in [triple.subject(), triple.predicate(), triple.object()] {
                collect(&term, found);
            }
        }
        _ => {}
    }
}

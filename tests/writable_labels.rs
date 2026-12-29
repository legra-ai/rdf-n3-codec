//! What was read can be written as RDF with its labels.

use std::{
    collections::{BTreeSet, HashMap},
    num::NonZeroUsize,
};

use iri_rfc3987::Iri;
use rdf_n3_codec::{BlankNodeView, Item, N3Reader, Term};
use rdf_structural_model::{
    BlankNodeId, BlankNodeLabel, DatasetItem, GraphName, Quad, Subject, Term as RdfTerm, Triple,
};
use rdf_turtle_codec::{RdfVersion, Syntax, TurtleReader, TurtleWriter, WriterLimits};

const LIMITS: rdf_n3_codec::ReadLimits = rdf_n3_codec::ReadLimits {
    token_bytes: ROOM,
    prefixes: 0,
};
const ROOM: NonZeroUsize = NonZeroUsize::new(4096).unwrap();

/// Nodes without a label in the document and in two formulas, and the label
/// `x` in all three, which makes three nodes.
const DOCUMENT: &str = "[] <urn:p> [ <urn:q> _:x ] , ( _:x [] ) .
{ _:x <urn:p> [] , _:y . } <urn:q> { _:x <urn:p> [] , _:x . } .
";

fn scope() -> Iri<String> {
    Iri::parse_owned("urn:scope".to_owned()).unwrap()
}

/// [`DOCUMENT`], and after it a statement for each of `labels`.
fn followed_by(labels: &BTreeSet<String>) -> String {
    let line = |label| format!("_:{label} <urn:p> _:{label} .\n");
    DOCUMENT.to_owned() + &labels.iter().map(line).collect::<String>()
}

/// Two nodes of N3 and how they are named in RDF.
type Pair = [(String, BlankNodeId); 2];

/// The nodes of each statement between two blank nodes, also in a formula.
async fn read(text: &str) -> Vec<Pair> {
    let mut reader = N3Reader::new(text.as_bytes(), LIMITS);
    let mut pairs = Vec::new();
    while let Some(item) = reader.lend_item().await.unwrap() {
        if let Item::Statement(statement) = item
            && let (Term::BlankNode(subject), Term::BlankNode(object)) =
                (statement.subject, statement.object)
        {
            let node = |view: BlankNodeView<'_>| {
                let identity = format!("{}{}", view.formula(), view.label());
                (identity, view.to_blank_node(&scope()).unwrap())
            };
            pairs.push([node(subject), node(object)]);
        }
    }
    pairs
}

fn labels(pairs: &[Pair]) -> BTreeSet<String> {
    let nodes = pairs.iter().flatten();
    nodes.map(|(_, node)| node.label().to_owned()).collect()
}

/// Names numbered in order of appearance.
fn numbered<'a>(names: impl Iterator<Item = &'a str>) -> Vec<usize> {
    let mut numbers = HashMap::new();
    names
        .map(|name| {
            let next = numbers.len();
            *numbers.entry(name).or_insert(next)
        })
        .collect()
}

/// The labels of `pairs` after Turtle has written and read them.
async fn through_turtle(pairs: &[Pair]) -> Vec<String> {
    let limits = WriterLimits {
        item_bytes: ROOM,
        prefixes: 0,
    };
    let mut text = Vec::new();
    let mut writer = TurtleWriter::with_limits(&mut text, scope(), RdfVersion::V12, limits)
        .preserving_blank_node_labels();
    for [(_, subject), (_, object)] in pairs {
        let triple = Triple::new(
            Subject::BlankNode(subject.clone()),
            Iri::parse_owned("urn:p".to_owned()).unwrap(),
            RdfTerm::BlankNode(object.clone()),
        );
        let quad = Quad::new(triple, GraphName::Default);
        writer
            .write_dataset_item(&DatasetItem::Quad(quad))
            .await
            .unwrap();
    }
    writer.finish().await.unwrap();
    let limits = rdf_turtle_codec::ReadLimits {
        token_bytes: ROOM,
        prefixes: 0,
    };
    let mut reader = TurtleReader::new(&text[..], Syntax::Turtle, RdfVersion::V12, scope(), limits);
    let mut labels = Vec::new();
    while let Some(item) = reader.next_item().await.unwrap() {
        if let DatasetItem::Quad(quad) = item
            && let (Subject::BlankNode(subject), RdfTerm::BlankNode(object)) =
                (quad.triple().subject(), quad.triple().object())
        {
            labels.extend([subject.label().to_owned(), object.label().to_owned()]);
        }
    }
    labels
}

#[tokio::test]
async fn the_nodes_of_formulas_stay_apart_in_rdf() {
    let plain = labels(&read(&followed_by(&BTreeSet::new())).await);
    let mut own: BTreeSet<String> = plain.clone();
    own.remove("x");
    for _ in 0..3 {
        let pairs = read(&followed_by(&own)).await;
        let nodes = || pairs.iter().flatten();
        let expected = numbered(nodes().map(|(identity, _)| identity.as_str()));
        assert_eq!(numbered(nodes().map(|(_, node)| node.label())), expected);
        let again = through_turtle(&pairs).await;
        assert_eq!(numbered(again.iter().map(String::as_str)), expected);
        assert_eq!(labels(&pairs).len(), plain.len() + own.len());
        own.extend(labels(&pairs));
        own.remove("x");
    }
}

#[tokio::test]
async fn the_label_of_the_document_comes_back() {
    let pairs = read("_:x <urn:p> _:_-7 . _:0 <urn:p> [] .").await;
    let [first, second] = &pairs[..] else {
        panic!("two statements")
    };
    let made = [first, second].map(|pair| pair.each_ref().map(|(_, node)| node.label()));
    assert_eq!(made, [["x", "_-d_-7"], ["0", "_-1"]]);
    let own = made.map(|pair| pair.map(BlankNodeLabel::document_label));
    let own = own
        .each_ref()
        .map(|pair| pair.each_ref().map(Option::as_deref));
    assert_eq!(own, [[Some("x"), Some("_-7")], [Some("0"), None]]);
}

#[tokio::test]
async fn every_read_gives_the_same_labels() {
    assert_eq!(read(DOCUMENT).await, read(DOCUMENT).await);
}

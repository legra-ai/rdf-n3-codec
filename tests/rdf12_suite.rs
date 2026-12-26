//! The Turtle 1.2 suites of the W3C, compared with a Turtle reader.

mod support;

use rdf_n3_codec::{Dialect, N3Reader, N3Writer, ReadError};
use support::{
    LIMITS, WRITE_LIMITS, copy,
    graph::Graph,
    iri,
    manifest::{Kind, Manifest},
    random::Random,
    turtle,
};

async fn read(text: &[u8], base: &str, dialect: Dialect) -> Result<Graph, ReadError> {
    let mut reader = N3Reader::new(text, LIMITS)
        .with_base(iri(base))
        .with_dialect(dialect);
    Graph::read(&mut reader).await
}

const LITERAL_SUBJECT: &str = "a literal is a subject";
const TRIPLE_SUBJECT: &str = "a triple term is a subject";
const TERM_VERB: &str = "a term that is no IRI is a verb";

/// Valid N3 that the suite has as invalid Turtle: any term can stand anywhere.
const N3_ONLY: [(&str, &str); 12] = [
    ("nt-ttl12-bad-01", TERM_VERB),
    ("nt-ttl12-bad-02", LITERAL_SUBJECT),
    ("nt-ttl12-bad-03", TERM_VERB),
    ("nt-ttl12-bad-04", TERM_VERB),
    ("nt-ttl12-bad-05", TRIPLE_SUBJECT),
    ("nt-ttl12-bad-06", TERM_VERB),
    ("nt-ttl12-bad-07", LITERAL_SUBJECT),
    ("nt-ttl12-bad-08", TERM_VERB),
    ("nt-ttl12-bad-09", TERM_VERB),
    ("turtle12-bad-1", TERM_VERB),
    ("turtle12-bad-2", LITERAL_SUBJECT),
    ("turtle12-bad-3", TERM_VERB),
];

#[tokio::test]
async fn turtle_12_suite() {
    let (mut found, mut tests, mut both) = (Vec::new(), 0, 0);
    for test in Manifest::turtle_12().tests {
        tests += 1;
        let ours = read(&test.action, &test.base, Dialect::Extended).await;
        let theirs = turtle::read(&test.action, &test.base).await;
        match (test.kind, ours, theirs) {
            (Kind::Negative | Kind::NegativeEvaluation, Err(_), Err(_)) => {}
            (Kind::Negative | Kind::NegativeEvaluation, Ok(_), Err(_)) => found.push(test.name),
            (Kind::Positive | Kind::Evaluation, Ok(ours), Ok(theirs)) => {
                both += 1;
                assert!(
                    ours.is_isomorphic(&theirs),
                    "{}: {ours:#?} {theirs:#?}",
                    test.name
                );
                if let Some((base, result)) = &test.result {
                    let expected = turtle::read(result, base).await.unwrap();
                    assert!(ours.is_isomorphic(&expected), "{}", test.name);
                }
            }
            (kind, ours, theirs) => panic!(
                "{} is {kind:?}: {:?}, Turtle reader: {:?}",
                test.name,
                ours.err(),
                theirs.err()
            ),
        }
    }
    let known: Vec<&str> = N3_ONLY.iter().map(|(name, _)| *name).collect();
    assert_eq!(found, known);
    assert_eq!((tests, both), (109, 73));
}

/// What the writer writes, both readers read as the same graph.
#[tokio::test]
async fn both_readers_read_what_is_written() {
    for test in Manifest::turtle_12().tests {
        let Ok(graph) = read(&test.action, &test.base, Dialect::Extended).await else {
            continue;
        };
        let mut reader = N3Reader::new(&*test.action, LIMITS).with_base(iri(&test.base));
        let text = copy(&mut reader, N3Writer::new(Vec::new(), WRITE_LIMITS))
            .await
            .unwrap();
        let shown = String::from_utf8_lossy(&text);
        let again = read(&text, "urn:other:base", Dialect::Extended)
            .await
            .unwrap();
        assert!(graph.is_isomorphic(&again), "{}: {shown}", test.name);
        if turtle::read(&test.action, &test.base).await.is_ok() {
            let turtle = turtle::read(&text, "urn:other:base").await.unwrap();
            assert!(graph.is_isomorphic(&turtle), "{}: {shown}", test.name);
        }
    }
}

/// The current grammar has only what RDF 1.1 has.
#[tokio::test]
async fn current_dialect_refuses_rdf_12() {
    let mut refused = 0;
    for test in Manifest::turtle_12().tests {
        if read(&test.action, &test.base, Dialect::Extended)
            .await
            .is_err()
        {
            continue;
        }
        let text = String::from_utf8_lossy(&test.action).to_lowercase();
        let new = ["<<", "{|", "~", "--ltr", "--rtl", "version"]
            .iter()
            .any(|syntax| text.contains(syntax));
        let result = read(&test.action, &test.base, Dialect::Current).await;
        match result {
            Err(ReadError::Unsupported(_)) if new => refused += 1,
            Ok(_) if !new => {}
            other => panic!("{}: {:?}", test.name, other.err()),
        }
    }
    assert!(refused > 70, "{refused}");
}

/// A random term of N-Triples. Triple terms stand only as objects.
fn term(random: &mut Random, object: bool, depth: usize) -> String {
    const NAMES: [&str; 4] = ["<urn:a>", "<urn:b>", "_:a1", "_:n"];
    const LITERALS: [&str; 6] = [
        "\"x\"",
        "\"\"@en",
        "\"\u{e9}\\\"\\n\"@en--ltr",
        "\"x\"@ar--rtl",
        "\"1\"^^<http://www.w3.org/2001/XMLSchema#integer>",
        "\"x\"^^<urn:t>",
    ];
    match random.below(if object { 4 } else { 2 }) {
        2 => random.pick(&LITERALS).to_owned(),
        3 if depth > 0 => format!(
            "<<( {} {} {} )>>",
            term(random, false, 0),
            verb(random),
            term(random, true, depth - 1)
        ),
        _ => random.pick(&NAMES).to_owned(),
    }
}

fn verb(random: &mut Random) -> &'static str {
    random.pick(&[
        "<urn:p>",
        "<urn:q>",
        "<http://www.w3.org/1999/02/22-rdf-syntax-ns#type>",
        "<http://www.w3.org/1999/02/22-rdf-syntax-ns#reifies>",
    ])
}

#[tokio::test]
async fn any_rdf_12_graph_is_written_and_read_back() {
    for seed in 0..2_000 {
        let mut random = Random::new(seed);
        let lines: String = (0..8)
            .map(|_| {
                let (subject, verb) = (term(&mut random, false, 0), verb(&mut random));
                format!("{subject} {verb} {} .\n", term(&mut random, true, 4))
            })
            .collect();
        let graph = turtle::read(lines.as_bytes(), "urn:base").await.unwrap();
        let mut reader = N3Reader::new(lines.as_bytes(), LIMITS);
        let writer = N3Writer::new(Vec::new(), WRITE_LIMITS);
        let text = copy(&mut reader, writer).await.unwrap();
        let shown = String::from_utf8_lossy(&text);
        for again in [
            read(&text, "urn:base", Dialect::Extended).await.unwrap(),
            turtle::read(&text, "urn:base").await.unwrap(),
        ] {
            assert!(graph.is_isomorphic(&again), "{lines}\n{shown}");
        }
    }
}

//! The test suites of the N3 Community Group at the pinned commit.

mod support;

use std::collections::BTreeMap;

use rdf_n3_codec::{Dialect, N3Reader, ReadError};
use support::{
    LIMITS,
    graph::Graph,
    iri,
    manifest::{Kind, Manifest, Test},
};

/// How a suite is read.
#[derive(Clone, Copy)]
struct Setup {
    dialect: Dialect,
    implied_default_prefix: bool,
}

impl Setup {
    async fn graph(self, text: &[u8], base: &str) -> Result<Graph, ReadError> {
        let mut reader = N3Reader::new(text, LIMITS)
            .with_base(iri(base))
            .with_dialect(self.dialect)
            .with_implied_default_prefix(self.implied_default_prefix);
        Graph::read(&mut reader).await
    }

    /// What is wrong, if anything.
    async fn run(self, test: &Test) -> Option<String> {
        let graph = self.graph(&test.action, &test.base).await;
        match (test.kind, graph) {
            (Kind::Positive, Ok(_)) | (Kind::Negative | Kind::NegativeEvaluation, Err(_)) => None,
            (Kind::Negative | Kind::NegativeEvaluation, Ok(_)) => Some("accepted".to_owned()),
            (_, Err(error)) => Some(format!("refused: {error}")),
            (Kind::Evaluation, Ok(graph)) => {
                let (address, result) = test.result.as_ref()?;
                let expected = if address.ends_with(".n3") {
                    self.graph(result, address).await.unwrap()
                } else {
                    Graph::expected(result)
                };
                (!graph.is_isomorphic(&expected)).then(|| "other statements".to_owned())
            }
        }
    }

    /// Checks that exactly the `known` tests fail, and returns the number of
    /// tests and of those that pass.
    async fn check(self, tests: &[&Test], known: &[(&str, &str)]) -> (usize, usize) {
        let mut failures = BTreeMap::new();
        for test in tests {
            if let Some(failure) = self.run(test).await {
                failures.insert(test.name.as_str(), failure);
            }
        }
        for (name, failure) in &failures {
            println!("{name}: {failure}");
        }
        let expected: Vec<&str> = known.iter().map(|(name, _)| *name).collect();
        let found: Vec<&str> = failures.keys().copied().collect();
        assert_eq!(found, expected, "failures that are not as documented");
        (tests.len(), tests.len() - failures.len())
    }
}

const DEFAULT: Setup = Setup {
    dialect: Dialect::Extended,
    implied_default_prefix: true,
};
const CURRENT: Setup = Setup {
    dialect: Dialect::Current,
    implied_default_prefix: true,
};

fn parser_manifest() -> Manifest {
    Manifest::read(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/suite/N3Tests/"),
        "manifest-parser.ttl",
        "https://w3c.github.io/N3/tests/N3Tests/",
    )
}

fn current(manifest: &Manifest) -> Vec<&Test> {
    manifest
        .tests
        .iter()
        .filter(|test| !test.rejected)
        .collect()
}

fn rejected(manifest: &Manifest, negative: bool) -> Vec<&Test> {
    manifest
        .tests
        .iter()
        .filter(|test| test.rejected && (test.kind == Kind::Negative) == negative)
        .collect()
}

const LEXICAL: &str = "the result normalises numbers (`2` for `00002`); lexical forms are kept";
const EMPTY: &str = "the result has the literal `true` for `{}`; the empty formula is kept";
const IMPLIED_BY: &str = "the result has `log:isImpliedBy`; the specification says `log:impliedBy`";

/// The tests of the current grammar that fail, and why.
const KNOWN: [(&str, &str); 6] = [
    ("cwm_syntax_numbers.n3", LEXICAL),
    ("empty_graph_eval", EMPTY),
    ("empty_graph_implies_eval", EMPTY),
    ("isImpliedBy", IMPLIED_BY),
    ("isImpliedBy_bcRule", IMPLIED_BY),
    ("isImpliedBy_graphs", IMPLIED_BY),
];

#[tokio::test]
async fn n3_parser_suite() {
    let manifest = parser_manifest();
    let tests = current(&manifest);
    assert_eq!(DEFAULT.check(&tests, &KNOWN).await, (214, 208));
    assert_eq!(CURRENT.check(&tests, &KNOWN).await, (214, 208));
}

/// Apart from the IRI, the results for `<=` are as expected.
#[tokio::test]
async fn implied_by_differs_only_in_its_iri() {
    let manifest = parser_manifest();
    for (name, _) in KNOWN.iter().filter(|(_, reason)| *reason == IMPLIED_BY) {
        let mut test = manifest
            .tests
            .iter()
            .find(|test| test.name == *name)
            .unwrap()
            .clone();
        let (address, result) = test.result.unwrap();
        let result = String::from_utf8(result)
            .unwrap()
            .replace("log#isImpliedBy", "log#impliedBy");
        test.result = Some((address, result.into_bytes()));
        assert_eq!(DEFAULT.run(&test).await, None, "{name}");
    }
}

/// Tests that the Community Group rejected, because the grammar dropped their
/// syntax. The documents that were valid are read, and those that were not are
/// refused where the older syntax is.
#[tokio::test]
async fn rejected_n3_parser_tests() {
    let manifest = parser_manifest();
    let valid = rejected(&manifest, false);
    assert_eq!(DEFAULT.check(&valid, &[]).await, (8, 8));
    let invalid = rejected(&manifest, true);
    let known = [(
        "extra_bad_prefix2.n3",
        "its undeclared empty prefix is the base and `#`, as other tests expect",
    )];
    assert_eq!(CURRENT.check(&invalid, &known).await, (8, 7));
}

/// Documents with older syntax, or that look wrong but are not.
#[tokio::test]
async fn what_the_current_grammar_says_of_doubtful_documents() {
    let directory = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/suite/N3Tests/");
    for (file, older) in [
        ("cwm_syntax/keywords1.n3", Some("@keywords")),
        ("cwm_syntax/keywords2.n3", Some("@keywords")),
        ("cwm_syntax/this-quantifiers-ref.n3", Some("@forSome")),
        ("graph/empty_graph.n3", None),
        ("cwm_syntax/qual-after-user.n3", None),
        ("cwm_syntax/trailing-semicolon-ref.nt", None),
        ("extra/bad_prefix2.n3", None),
        ("new_syntax/caret_pos.n3", None),
    ] {
        let text = std::fs::read(format!("{directory}{file}")).unwrap();
        assert!(
            DEFAULT.graph(&text, "http://e.org/x").await.is_ok(),
            "{file}"
        );
        let refused = match CURRENT.graph(&text, "http://e.org/x").await {
            Ok(_) => None,
            Err(ReadError::Unsupported(syntax)) => Some(syntax),
            Err(error) => panic!("{file}: {error}"),
        };
        assert_eq!(refused, older, "{file}");
    }
}

#[tokio::test]
async fn turtle_suite() {
    let manifest = Manifest::read(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/suite/TurtleTests/"),
        "manifest.ttl",
        "https://w3c.github.io/N3/tests/TurtleTests/",
    );
    let tests = current(&manifest);
    assert_eq!(CURRENT.check(&tests, &[]).await, (297, 297));
    // Older N3 has `@keywords`, `@forAll` and `@forSome`; Turtle never had.
    let older = "older N3 syntax, which is no Turtle";
    let known = [
        ("turtle-syntax-bad-n3-extras-07", older),
        ("turtle-syntax-bad-n3-extras-08", older),
        ("turtle-syntax-bad-n3-extras-11", older),
        ("turtle-syntax-bad-n3-extras-12", older),
        ("turtle-syntax-bad-n3-extras-13", older),
    ];
    assert_eq!(DEFAULT.check(&tests, &known).await, (297, 292));
}

/// Documents of the extended suite that are no N3 in any dialect. The
/// Community Group rejected them, and its suite expects no parser to read them.
const NOT_N3: [(&str, &str); 16] = [
    (
        "04test_LanguageQ.n3",
        "a variable with a language tag, `?D@de`",
    ),
    (
        "04test_icalQ001.n3",
        "a variable with a datatype, `?B^^xsd:dateTime`",
    ),
    ("04test_icalQ002.n3", "a variable with a datatype"),
    ("04test_icalR.n3", "a variable with a datatype"),
    (
        "04test_metastaticP.n3",
        "a blank node without a label, `_:`",
    ),
    ("04test_metastaticR.n3", "a blank node without a label"),
    (
        "04test_query-survey-11.n3",
        "a variable with a language tag",
    ),
    ("04test_query-survey-13.n3", "a variable with a datatype"),
    ("07test_biR.n3", "an arithmetic expression, `+ 4 - 29`"),
    ("07test_irR.n3", "a blank node without a label"),
    ("07test_m3bP.n3", "a blank node without a label"),
    ("07test_nbbn_result.n3", "a blank node without a label"),
    ("07test_orP.n3", "a blank node without a label"),
    ("07test_ptP.n3", "a blank node without a label"),
    ("07test_rsP.n3", "a blank node without a label"),
    ("07test_utf8.n3", "bytes that are not UTF-8"),
];

/// Needs the Community Group's `tests` directory in `N3_TESTS`.
#[tokio::test]
#[ignore = "needs a 23 MB download"]
async fn n3_extended_suite() {
    let directory = std::env::var("N3_TESTS").unwrap();
    let manifest = Manifest::read(
        &format!("{directory}/N3Tests/"),
        "manifest-extended.ttl",
        "https://w3c.github.io/N3/tests/N3Tests/",
    );
    assert_eq!(DEFAULT.check(&current(&manifest), &[]).await, (871, 871));
    assert_eq!(
        DEFAULT.check(&rejected(&manifest, false), &NOT_N3).await,
        (107, 91)
    );
}

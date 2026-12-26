//! Test manifests, read with an independent Turtle parser.

use std::{collections::BTreeMap, path::PathBuf};

use oxrdf::{NamedOrBlankNode, Term};
use oxttl::TurtleParser;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Kind {
    Positive,
    Negative,
    Evaluation,
    NegativeEvaluation,
}

#[derive(Clone, Debug)]
pub struct Test {
    pub name: String,
    pub kind: Kind,
    /// Tests that the Community Group rejected use syntax it dropped.
    pub rejected: bool,
    pub base: String,
    pub action: Vec<u8>,
    pub result: Option<(String, Vec<u8>)>,
}

pub struct Manifest {
    pub tests: Vec<Test>,
}

impl Manifest {
    /// Reads `file` in `directory`, whose address on the web is `web`.
    pub fn read(directory: &str, file: &str, web: &str) -> Self {
        let path = PathBuf::from(directory);
        let text = std::fs::read(path.join(file)).unwrap();
        let base = format!("{web}{file}");
        let mut subjects: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for triple in TurtleParser::new()
            .with_base_iri(&base)
            .unwrap()
            .for_slice(&text)
        {
            let triple = triple.unwrap();
            let (NamedOrBlankNode::NamedNode(subject), Term::NamedNode(object)) =
                (triple.subject, triple.object)
            else {
                continue;
            };
            let predicate = triple.predicate.as_str();
            let predicate = predicate.rsplit(['#', '/']).next().unwrap().to_owned();
            subjects
                .entry(subject.into_string())
                .or_default()
                .insert(predicate, object.into_string());
        }
        let load = |address: &String| std::fs::read(path.join(&address[web.len()..])).unwrap();
        let tests = subjects
            .into_iter()
            .filter_map(|(name, facts)| {
                let action = facts.get("action")?;
                let kind = match facts.get("type")?.rsplit('#').next()? {
                    "TestN3Eval" | "TestTurtleEval" => Kind::Evaluation,
                    "TestN3PositiveSyntax" | "TestTurtlePositiveSyntax" => Kind::Positive,
                    "TestN3NegativeSyntax" | "TestTurtleNegativeSyntax" => Kind::Negative,
                    "TestTurtleNegativeEval" => Kind::NegativeEvaluation,
                    other => panic!("unknown test type {other}"),
                };
                Some(Test {
                    name: name.rsplit('#').next()?.to_owned(),
                    kind,
                    rejected: facts
                        .get("approval")
                        .is_some_and(|approval| approval.ends_with("Rejected")),
                    base: action.clone(),
                    action: load(action),
                    result: facts
                        .get("result")
                        .map(|result| (result.clone(), load(result))),
                })
            })
            .collect();
        Self { tests }
    }

    /// The Turtle 1.2 tests of the W3C.
    pub fn turtle_12() -> Self {
        let read = |part| {
            let directory = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/suite/Turtle12/");
            let web = "https://w3c.github.io/rdf-tests/rdf/rdf12/rdf-turtle/";
            Self::read(
                &format!("{directory}{part}/"),
                "manifest.ttl",
                &format!("{web}{part}/"),
            )
        };
        let mut manifest = read("syntax");
        manifest.tests.extend(read("eval").tests);
        manifest
    }
}

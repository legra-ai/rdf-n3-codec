//! Whole documents as sets of statements, compared up to the names of blank
//! nodes and formulas.

use std::collections::{BTreeSet, HashMap};

use rdf_n3_codec::{Item, N3Reader, ReadError, Term};
use tokio::io::AsyncRead;

/// A term: a fixed text, or a node whose name does not matter.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Node {
    Fixed(String),
    Free(String),
}

/// A formula, subject, predicate and object.
pub type Row = [Node; 4];

#[derive(Debug, Default)]
pub struct Graph {
    pub rows: BTreeSet<Row>,
}

impl Graph {
    pub async fn read<R: AsyncRead + Unpin>(reader: &mut N3Reader<R>) -> Result<Self, ReadError> {
        let mut graph = Self::default();
        while let Some(item) = reader.lend_item().await? {
            if let Item::Statement(statement) = item {
                let formula = Term::Formula(statement.formula);
                graph.rows.insert(
                    [
                        formula,
                        statement.subject,
                        statement.predicate,
                        statement.object,
                    ]
                    .map(|term| Node::from(&term)),
                );
            }
        }
        Ok(graph)
    }

    /// Reads an expected result with an independent parser. The results are
    /// N-Triples, but some have literals as subjects, as only N3 allows.
    pub fn expected(text: &[u8]) -> Self {
        let mut graph = Self::default();
        for quad in oxttl::N3Parser::new().for_slice(text) {
            let quad = quad.unwrap();
            assert!(
                quad.graph_name.is_default_graph(),
                "no formulas in N-Triples"
            );
            graph.rows.insert([
                Node::Fixed("{0}".to_owned()),
                Node::from_oxttl(&quad.subject),
                Node::from_oxttl(&quad.predicate),
                Node::from_oxttl(&quad.object),
            ]);
        }
        graph
    }

    pub fn is_isomorphic(&self, other: &Self) -> bool {
        self.rows.len() == other.rows.len() && {
            let mut rows: Vec<&Row> = self.rows.iter().collect();
            // Rows with fewer free nodes leave fewer choices.
            rows.sort_by_key(|row| row.iter().filter(|n| matches!(n, Node::Free(_))).count());
            Matching {
                rows,
                others: other.rows.iter().collect(),
                forward: HashMap::new(),
                backward: HashMap::new(),
            }
            .solve(0, &mut vec![false; other.rows.len()])
        }
    }
}

struct Matching<'a> {
    rows: Vec<&'a Row>,
    others: Vec<&'a Row>,
    forward: HashMap<&'a Node, &'a Node>,
    backward: HashMap<&'a Node, &'a Node>,
}

impl<'a> Matching<'a> {
    fn solve(&mut self, at: usize, used: &mut Vec<bool>) -> bool {
        let Some(row) = self.rows.get(at).copied() else {
            return true;
        };
        for index in 0..self.others.len() {
            if used[index] {
                continue;
            }
            let other = self.others[index];
            let mut bound = Vec::new();
            if row
                .iter()
                .zip(other)
                .all(|(a, b)| self.bind(a, b, &mut bound))
            {
                used[index] = true;
                if self.solve(at + 1, used) {
                    return true;
                }
                used[index] = false;
            }
            for (a, b) in bound {
                self.forward.remove(a);
                self.backward.remove(b);
            }
        }
        false
    }

    fn bind(&mut self, a: &'a Node, b: &'a Node, bound: &mut Vec<(&'a Node, &'a Node)>) -> bool {
        match (a, b) {
            (Node::Fixed(a), Node::Fixed(b)) => a == b,
            (Node::Free(_), Node::Free(_)) => match (self.forward.get(a), self.backward.get(b)) {
                (Some(known), Some(back)) => *known == b && *back == a,
                (None, None) => {
                    self.forward.insert(a, b);
                    self.backward.insert(b, a);
                    bound.push((a, b));
                    true
                }
                _ => false,
            },
            _ => false,
        }
    }
}

impl From<&Term<'_>> for Node {
    fn from(term: &Term<'_>) -> Self {
        match term {
            Term::BlankNode(blank) => Self::Free(format!("{}{}", blank.formula(), blank.label())),
            Term::Formula(formula) if !formula.is_document() => Self::Free(formula.to_string()),
            Term::Literal(literal) => Self::literal(
                literal.lexical(),
                literal.datatype().as_str(),
                literal.language().map(|language| language.as_str()),
            ),
            term => Self::Fixed(term.to_string()),
        }
    }
}

impl Node {
    fn literal(lexical: &str, datatype: &str, language: Option<&str>) -> Self {
        let language = language.map(str::to_ascii_lowercase);
        Self::Fixed(format!("{lexical:?} {datatype} {language:?}"))
    }

    fn from_oxttl(term: &oxttl::n3::N3Term) -> Self {
        match term {
            oxttl::n3::N3Term::NamedNode(iri) => Self::Fixed(format!("<{}>", iri.as_str())),
            oxttl::n3::N3Term::BlankNode(blank) => Self::Free(blank.as_str().to_owned()),
            oxttl::n3::N3Term::Literal(literal) => Self::literal(
                literal.value(),
                literal.datatype().as_str(),
                literal.language(),
            ),
            oxttl::n3::N3Term::Variable(_) => panic!("no variables in N-Triples"),
        }
    }
}

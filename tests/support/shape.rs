//! All that a document says, independent of the names of nodes and formulas.

use std::{
    collections::{BTreeMap, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
};

use rdf_n3_codec::{Item, StatementOrigin, Term};

/// A part of a row: a text, or a node whose name does not matter.
#[derive(Clone, Debug)]
enum Part {
    Fixed(String),
    Free(String),
    Triple(Box<[Part; 3]>),
}

/// Statements, formulas and quantifiers, also those that no statement uses.
#[derive(Default)]
pub struct Shape {
    rows: Vec<Vec<Part>>,
}

impl Shape {
    /// How far a node looks around itself.
    const ROUNDS: usize = 12;

    pub fn add(&mut self, item: &Item<'_>) {
        let fixed = |text: String| Part::Fixed(text);
        self.rows.push(match item {
            Item::FormulaStart { formula, parent } => vec![
                fixed("formula".to_owned()),
                Part::from(&Term::Formula(*parent)),
                Part::from(&Term::Formula(*formula)),
            ],
            Item::FormulaEnd { .. } => return,
            Item::Quantifier(quantifier) => vec![
                fixed("quantifier".to_owned()),
                Part::from(&Term::Formula(quantifier.variable.scope())),
                Part::from(&Term::Variable(quantifier.variable)),
            ],
            Item::Statement(statement) => vec![
                fixed(format!(
                    "list: {}",
                    statement.origin == StatementOrigin::List
                )),
                Part::from(&Term::Formula(statement.formula)),
                Part::from(&statement.subject),
                Part::from(&statement.predicate),
                Part::from(&statement.object),
            ],
        });
    }

    /// Equal for documents that say the same. Documents that do not have
    /// different ones, unless they differ only far from every fixed text.
    pub fn fingerprint(&self) -> Vec<u64> {
        let mut colours: BTreeMap<&str, u64> = BTreeMap::new();
        for _ in 0..Self::ROUNDS {
            let mut seen: BTreeMap<&str, Vec<(usize, u64)>> = BTreeMap::new();
            for row in &self.rows {
                let colour = Self::row(row, &colours);
                for (at, part) in row.iter().enumerate() {
                    part.free(at, &mut |name, at| {
                        seen.entry(name).or_default().push((at, colour));
                    });
                }
            }
            colours = seen
                .into_iter()
                .map(|(name, mut around)| {
                    around.sort_unstable();
                    (name, Self::hash(&around))
                })
                .collect();
        }
        let mut rows: Vec<u64> = self
            .rows
            .iter()
            .map(|row| Self::row(row, &colours))
            .collect();
        rows.sort_unstable();
        rows
    }

    fn row(row: &[Part], colours: &BTreeMap<&str, u64>) -> u64 {
        let parts: Vec<u64> = row
            .iter()
            .map(|part| match part {
                Part::Fixed(text) => Self::hash(text),
                Part::Free(name) => colours.get(name.as_str()).copied().unwrap_or_default(),
                Part::Triple(parts) => Self::row(&**parts, colours),
            })
            .collect();
        Self::hash(&parts)
    }

    fn hash(value: &impl Hash) -> u64 {
        let mut hasher = DefaultHasher::new();
        value.hash(&mut hasher);
        hasher.finish()
    }
}

impl Part {
    /// Calls `found` for each node, with a number for its place.
    fn free<'a>(&'a self, at: usize, found: &mut impl FnMut(&'a str, usize)) {
        match self {
            Self::Fixed(_) => {}
            Self::Free(name) => found(name, at),
            Self::Triple(parts) => {
                for (index, part) in parts.iter().enumerate() {
                    part.free(at * 4 + index + 5, &mut *found);
                }
            }
        }
    }
}

impl From<&Term<'_>> for Part {
    fn from(term: &Term<'_>) -> Self {
        match term {
            Term::BlankNode(blank) => Self::Free(format!("{}{}", blank.formula(), blank.label())),
            Term::Formula(formula) if !formula.is_document() => Self::Free(formula.to_string()),
            Term::Literal(literal) => {
                Self::Fixed(format!("{literal} {:?}", literal.datatype_origin()))
            }
            Term::Triple(triple) => {
                Self::Triple(Box::new(triple.terms().map(|term| Self::from(&term))))
            }
            Term::Variable(variable) => {
                Self::Fixed(format!("{:?} {}", variable.kind(), variable.name()))
            }
            term => Self::Fixed(term.to_string()),
        }
    }
}

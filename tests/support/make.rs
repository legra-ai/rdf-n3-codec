//! Items made by hand.

use iri_rfc3987::Iri;
use rdf_n3_codec::{FormulaId, Item, Statement, Term};

use super::iri;

/// Makes items about `<urn:a>`.
pub struct Make {
    pub a: Iri<String>,
    pub first: Iri<String>,
    pub rest: Iri<String>,
}

pub const ONE: FormulaId = FormulaId::new(1);

impl Make {
    pub fn new() -> Self {
        const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
        Self {
            a: iri("urn:a"),
            first: iri(&format!("{RDF}first")),
            rest: iri(&format!("{RDF}rest")),
        }
    }

    pub fn a(&self) -> Term<'_> {
        Term::Iri((&self.a).into())
    }

    pub fn first(&self) -> Term<'_> {
        Term::Iri((&self.first).into())
    }

    /// `term <urn:a> <urn:a>`.
    pub fn about<'a>(&'a self, term: Term<'a>) -> Item<'a> {
        Item::Statement(Statement::new(term, self.a(), self.a()))
    }
}

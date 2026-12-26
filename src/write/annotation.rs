//! Triple terms with a formula or a list, which only an annotation can write.

use super::{
    WriteError,
    fragment::Inline,
    level::{Level, Place},
    part::Part,
    spelling::{Role, Spelling},
    statement::{Operand, Standing},
};
use crate::{
    item::Statement,
    term::{Term, TripleView},
    vocabulary::Vocabulary,
};

impl Level {
    /// Writes `statement` as `~ :r` behind the open statement that it is about,
    /// if its object is the triple of that statement and has a term that N3
    /// cannot write a second time. `false` if it is a statement like any other.
    pub(super) fn annotate(
        &mut self,
        statement: &Statement<'_>,
        spelling: &mut Spelling,
    ) -> Result<bool, WriteError> {
        for term in [&statement.subject, &statement.predicate] {
            self.refuse_inline(term)?;
        }
        let Term::Triple(triple) = &statement.object else {
            return Ok(false);
        };
        let Some(inline) = self.inline_part(*triple, 1)? else {
            return Ok(false);
        };
        let named = matches!(
            statement.subject,
            Term::Iri(_) | Term::BlankNode(_) | Term::Variable(_)
        );
        let reifies = matches!(statement.predicate, Term::Iri(iri)
            if iri.as_str() == Vocabulary::Reifies.as_str());
        if !named || !reifies {
            return Err(inline.used());
        }
        let parts = [
            self.part(&triple.subject(), Role::Subject, spelling)?,
            self.part(&triple.predicate(), Role::Verb, spelling)?,
            self.part(&triple.object(), Role::Object, spelling)?,
        ];
        let Some(index) = self.open.iter().rposition(|open| open.states(&parts)) else {
            return Err(inline.used());
        };
        spelling.allow("RDF 1.2 annotations")?;
        let mut text = b" ~ ".to_vec();
        spelling.term(&statement.subject, Role::Part, self.formula, &mut text)?;
        self.close(index + 1);
        self.put(Place::Open(index), &text);
        self.open[index].annotated = true;
        Ok(true)
    }

    /// The first formula or list in `triple`, which stands `levels` deep. A
    /// list is known by the statement or the text that has it.
    fn inline_part(
        &self,
        triple: TripleView<'_>,
        levels: usize,
    ) -> Result<Option<Inline>, WriteError> {
        Spelling::check_levels(levels)?;
        for term in &triple.terms() {
            let found = match term {
                Term::Triple(inner) => self.inline_part(*inner, levels + 1)?,
                _ => self.inline(term),
            };
            if found.is_some() {
                return Ok(found);
            }
        }
        Ok(None)
    }

    fn refuse_inline(&self, term: &Term<'_>) -> Result<(), WriteError> {
        let Term::Triple(triple) = term else {
            return Ok(());
        };
        match self.inline_part(*triple, 1)? {
            Some(inline) => Err(inline.used()),
            None => Ok(()),
        }
    }

    /// What `term` is, if it is a formula or the first node of a list.
    fn inline(&self, term: &Term<'_>) -> Option<Inline> {
        match term {
            Term::Formula(formula) => Some(Inline::Formula(*formula)),
            Term::BlankNode(_) => {
                let waiting = self.pending.iter().map(|fragment| &fragment.term);
                let used = self.open.iter().flat_map(Standing::inline_parts);
                waiting.chain(used).find(|inline| inline.is(term)).cloned()
            }
            _ => None,
        }
    }

    /// `term` as an open statement would have it.
    fn part(
        &self,
        term: &Term<'_>,
        role: Role,
        spelling: &mut Spelling,
    ) -> Result<Part, WriteError> {
        self.refuse_inline(term)?;
        Operand::repeated(term, self.inline(term), role, self.formula, spelling)
    }
}

impl Inline {
    /// It cannot be written a second time.
    fn used(self) -> WriteError {
        match self {
            Self::Formula(id) => WriteError::UnavailableFormula(id),
            Self::List(_) => WriteError::List("a triple term cannot have it"),
        }
    }
}

impl Standing {
    fn inline_parts(&self) -> impl Iterator<Item = &Inline> {
        let other = self.recent.then_some(&self.other);
        [Some(&self.hub), Some(&self.predicate), other]
            .into_iter()
            .flatten()
            .filter_map(|part| part.inline.as_ref())
    }

    /// Whether the last statement written here has these terms.
    fn states(&self, [subject, predicate, object]: &[Part; 3]) -> bool {
        let (hub, other) = if self.inverse {
            (object, subject)
        } else {
            (subject, object)
        };
        self.recent && self.hub == *hub && self.predicate == *predicate && self.other == *other
    }
}

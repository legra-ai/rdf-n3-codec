//! Statements without formulas and lists, which most documents consist of.

use super::{
    WriteError,
    level::Level,
    part::NameRef,
    spelling::{Role, Spelling},
};
use crate::{
    item::{Statement, StatementOrigin},
    term::Term,
};

/// A statement whose terms are written where they stand, as in Turtle.
#[derive(Debug)]
pub(super) struct Plain<'s, 'a> {
    statement: &'s Statement<'a>,
    subject: NameRef<'a>,
    predicate: NameRef<'a>,
}

/// How a statement goes on with the open one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Join {
    /// It has the same subject and predicate.
    Object,
    /// It has the same subject.
    Predicate,
    /// It does not, and the open one ends.
    Subject,
    /// No statement is open.
    First,
}

impl Level {
    /// `statement` as a plain one, if it is that and if nothing waits for its
    /// place.
    #[inline(always)]
    pub(super) fn plain<'s, 'a>(&self, statement: &'s Statement<'a>) -> Option<Plain<'s, 'a>> {
        let settled = self.pending.is_empty()
            && self.aside.is_empty()
            && match &*self.open {
                [] => true,
                [open] => !open.is_inline(),
                _ => false,
            };
        if !settled
            || statement.origin == StatementOrigin::List
            || matches!(statement.object, Term::Formula(_) | Term::Triple(_))
        {
            return None;
        }
        Some(Plain {
            statement,
            subject: NameRef::of(&statement.subject, self.formula)?,
            predicate: NameRef::of(&statement.predicate, self.formula)?,
        })
    }

    #[inline(always)]
    fn join(&self, plain: &Plain<'_, '_>) -> Join {
        match self.open.first() {
            None => Join::First,
            Some(open) if !open.hub.is(plain.subject) => Join::Subject,
            Some(open) if !open.predicate.is(plain.predicate) => Join::Predicate,
            Some(_) => Join::Object,
        }
    }

    /// Writes `plain` right to its place. Its names are compared before they
    /// are spelled, so what repeats is not spelled again.
    #[inline(always)]
    pub(super) fn write_plain(
        &mut self,
        plain: &Plain<'_, '_>,
        spelling: &mut Spelling,
    ) -> Result<(), WriteError> {
        let (statement, formula) = (plain.statement, self.formula);
        let join = self.join(plain);
        let (period, semicolon) = (self.period(), self.semicolon());
        if join == Join::First {
            self.open_statement();
        }
        let text = self.text.tail();
        let before = text.len();
        match join {
            Join::Object => text.extend_from_slice(b" , "),
            Join::Predicate => text.extend_from_slice(semicolon),
            Join::Subject | Join::First => {
                if join == Join::Subject {
                    text.extend_from_slice(period);
                }
                if !formula.is_document() {
                    text.push(b' ');
                }
                spelling.plain_term(&statement.subject, Role::Subject, formula, text)?;
                text.push(b' ');
            }
        }
        if join != Join::Object {
            spelling.plain_term(&statement.predicate, Role::Verb, formula, text)?;
            text.push(b' ');
        }
        spelling.plain_term(&statement.object, Role::Object, formula, text)?;
        self.added += text.len() - before;
        let Some(open) = self.open.first_mut() else {
            return Ok(());
        };
        open.recent = false;
        if join == Join::Object {
            return Ok(());
        }
        if join != Join::Predicate {
            open.hub.set(plain.subject);
        }
        open.predicate.set(plain.predicate);
        open.inverse = false;
        open.annotated = false;
        Ok(())
    }
}

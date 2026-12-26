//! Statements and lists.

use super::{
    WriteError,
    fragment::{Fragment, Inline, Links},
    level::{Level, Place},
    part::{NameRef, Part},
    rope::Rope,
    spelling::{Role, Spelling},
};
use crate::{
    item::{Statement, StatementOrigin},
    term::{FormulaId, Term},
    vocabulary::Vocabulary,
};

/// A term as it is written.
#[derive(Debug, Default)]
pub(super) struct Operand {
    /// The spelling, of a term that has one.
    text: Vec<u8>,
    /// What the term is. Its name is there only for a part of a statement that
    /// others may continue.
    part: Part,
    /// The text of an inline term. Without it the term is a part of an open
    /// statement.
    rope: Option<Rope>,
}

impl Operand {
    pub(super) fn clear(&mut self) {
        self.text.clear();
        self.part.clear();
        self.rope = None;
    }

    /// Makes this an inline term, with its text if no statement used it yet.
    pub(super) fn set_inline(&mut self, inline: Option<Inline>, rope: Option<Rope>) {
        self.part.inline = inline;
        self.rope = rope;
    }

    /// The part that `term` would be in an open statement, `inline` or spelled.
    pub(super) fn repeated(
        term: &Term<'_>,
        inline: Option<Inline>,
        role: Role,
        formula: FormulaId,
        spelling: &mut Spelling,
    ) -> Result<Part, WriteError> {
        let mut operand = Self::default();
        if inline.is_none() {
            spelling.term(term, role, formula, &mut operand.text)?;
        }
        operand.set_inline(inline, None);
        operand.identify(term, formula);
        Ok(operand.part)
    }

    /// Names the term, which is `term`.
    fn identify(&mut self, term: &Term<'_>, formula: FormulaId) {
        if !self.is_inline() {
            let name = NameRef::of(term, formula);
            self.part
                .set(name.unwrap_or_else(|| NameRef::spelled(&self.text)));
        }
    }

    const fn is_inline(&self) -> bool {
        self.part.inline.is_some()
    }

    /// Whether the term is written already, in an open statement.
    const fn is_used(&self) -> bool {
        self.is_inline() && self.rope.is_none()
    }

    /// Whether this is the term that an open statement has as `part`.
    fn continues(&self, part: &Part) -> bool {
        self.rope.is_none() && self.part == *part
    }

    fn available(&self) -> Result<(), WriteError> {
        match &self.part.inline {
            Some(Inline::Formula(id)) if self.rope.is_none() => {
                Err(WriteError::UnavailableFormula(*id))
            }
            Some(Inline::List(_)) if self.rope.is_none() => {
                Err(WriteError::List("another statement used it"))
            }
            _ => Ok(()),
        }
    }
}

/// A statement that may go on with another predicate or object.
#[derive(Debug, Default)]
pub(super) struct Standing {
    /// The term it starts with.
    pub(super) hub: Part,
    pub(super) predicate: Part,
    /// Whether `hub` is the object.
    pub(super) inverse: bool,
    /// The term at its end.
    pub(super) other: Part,
    /// Whether `other` is of the statement written last.
    pub(super) recent: bool,
    /// Whether that statement has a reifier. It stays open, as more may follow.
    pub(super) annotated: bool,
    pub(super) text: Rope,
}

impl Standing {
    pub(super) const fn is_inline(&self) -> bool {
        self.hub.inline.is_some() || self.predicate.inline.is_some() || self.annotated
    }
}

/// The parts of the statement at hand.
#[derive(Debug, Default)]
pub(super) struct Operands([Operand; 3]);

impl Level {
    /// Writes any statement: a link of a list, and one with a term that stands
    /// inline, or next to such a term.
    #[cold]
    pub(super) fn place(
        &mut self,
        statement: &Statement<'_>,
        spelling: &mut Spelling,
        operands: &mut Operands,
    ) -> Result<(), WriteError> {
        let terms = [&statement.subject, &statement.predicate, &statement.object];
        if terms.iter().any(|term| matches!(term, Term::Triple(_)))
            && self.annotate(statement, spelling)?
        {
            return Ok(());
        }
        if statement.origin == StatementOrigin::List {
            self.link(statement, spelling, operands)
        } else {
            self.statement(statement, spelling, operands)
        }
    }

    fn statement(
        &mut self,
        statement: &Statement<'_>,
        spelling: &mut Spelling,
        Operands([subject, predicate, object]): &mut Operands,
    ) -> Result<(), WriteError> {
        self.resolve(&statement.subject, subject)?;
        self.resolve(&statement.predicate, predicate)?;
        self.resolve(&statement.object, object)?;
        let inverse = (object.is_used() && !subject.is_used())
            || (statement.form.inverse && (object.is_inline() || predicate.is_inline()));
        let verb = if inverse { Role::Inverse } else { Role::Verb };
        for (term, role, operand) in [
            (&statement.subject, Role::Subject, &mut *subject),
            (&statement.predicate, verb, &mut *predicate),
            (&statement.object, Role::Object, &mut *object),
        ] {
            if !operand.is_inline() {
                spelling.term(term, role, self.formula, &mut operand.text)?;
            }
        }
        let (hub_term, hub, other_term, other) = if inverse {
            (&statement.object, object, &statement.subject, subject)
        } else {
            (&statement.subject, subject, &statement.object, object)
        };
        other.available()?;
        hub.identify(hub_term, self.formula);
        other.identify(other_term, self.formula);
        predicate.identify(&statement.predicate, self.formula);

        let alone = statement.origin == StatementOrigin::Written && !statement.form.nested;
        let (index, new_hub, new_predicate) = match self.continued(hub, predicate, alone) {
            Some(index) => {
                self.close(index + 1);
                if alone {
                    self.flush_pending(Place::Aside)?;
                }
                let open = &self.open[index];
                let same = open.inverse == inverse && predicate.continues(&open.predicate);
                (index, false, !same)
            }
            None => (self.make_room(alone)?, true, true),
        };
        if new_hub {
            hub.available()?;
            self.begin(Place::Open(index));
            self.put_operand(index, hub);
            std::mem::swap(&mut self.open[index].hub, &mut hub.part);
        }
        if new_predicate {
            predicate.available()?;
            let place = Place::Open(index);
            self.put(place, if new_hub { b" " } else { self.semicolon() });
            if inverse {
                self.put(place, b"is ");
            }
            self.put_operand(index, predicate);
            self.put(place, if inverse { b" of ".as_slice() } else { b" " });
            std::mem::swap(&mut self.open[index].predicate, &mut predicate.part);
            self.open[index].inverse = inverse;
        } else {
            self.put(Place::Open(index), b" , ");
        }
        self.put_operand(index, other);
        let open = &mut self.open[index];
        std::mem::swap(&mut open.other, &mut other.part);
        open.recent = true;
        open.annotated = false;
        // Nothing continues a path, so its terms need not be kept.
        if statement.origin == StatementOrigin::Path && self.open[index].is_inline() {
            self.close(index);
        }
        Ok(())
    }

    /// The open statement that one with these parts continues.
    ///
    /// What an annotation says of a statement does not, unless it must: more
    /// reifiers of that statement may follow.
    fn continued(&self, hub: &Operand, predicate: &Operand, alone: bool) -> Option<usize> {
        let used = hub.is_used() || predicate.is_used();
        let candidates = if used {
            0
        } else {
            self.open.len().saturating_sub(1)
        };
        (candidates..self.open.len()).rev().find(|index| {
            let open = &self.open[*index];
            (alone || used || !open.annotated)
                && hub.continues(&open.hub)
                && (!predicate.is_used() || predicate.continues(&open.predicate))
        })
    }

    /// Ends what the next statement ends, and opens it. `alone` says that it
    /// stands in no other one.
    fn make_room(&mut self, alone: bool) -> Result<usize, WriteError> {
        if alone {
            self.finish()?;
        } else if self.open.last().is_some_and(|last| !last.is_inline()) {
            self.close(self.open.len() - 1);
        }
        Ok(self.open_statement())
    }

    fn put_operand(&mut self, index: usize, operand: &mut Operand) {
        match operand.rope.take() {
            Some(rope) => self.put_rope(Place::Open(index), rope),
            None => self.put(Place::Open(index), &operand.text),
        }
    }

    /// A statement `node rdf:first member` or `node rdf:rest node`, which
    /// becomes a part of `( … )`.
    fn link(
        &mut self,
        statement: &Statement<'_>,
        spelling: &mut Spelling,
        Operands([member, ..]): &mut Operands,
    ) -> Result<(), WriteError> {
        let (Term::BlankNode(node), Term::Iri(predicate)) =
            (&statement.subject, &statement.predicate)
        else {
            return Err(WriteError::List("a node with rdf:first or rdf:rest"));
        };
        if node.formula() != self.formula {
            return Err(WriteError::OtherBlankNode {
                label: node.label().into(),
            });
        }
        if predicate.as_str() == Vocabulary::First.as_str() {
            self.resolve(&statement.object, member)?;
            member.available()?;
            if !member.is_inline() {
                spelling.term(
                    &statement.object,
                    Role::Object,
                    self.formula,
                    &mut member.text,
                )?;
            }
            self.member(node.label(), member);
            Ok(())
        } else if predicate.as_str() == Vocabulary::Rest.as_str() {
            self.rest(node.label(), &statement.object)
        } else {
            Err(WriteError::List("rdf:first or rdf:rest"))
        }
    }

    fn member(&mut self, node: &str, member: &mut Operand) {
        let rest = Links::Rest(node.into());
        let continues = self
            .pending
            .last()
            .is_some_and(|last| matches!(&last.links, Links::First(next) if **next == *node));
        if !continues {
            self.pending.push(Fragment {
                term: Inline::List(node.into()),
                links: Links::Complete,
                text: Rope::default(),
            });
        }
        let mut added = 0;
        if let Some(list) = self.pending.last_mut() {
            let separator: &[u8] = if continues { b" " } else { b"( " };
            list.links = rest;
            list.text.push(separator);
            added = separator.len();
            match member.rope.take() {
                Some(rope) => list.text.append(rope),
                None => {
                    list.text.push(&member.text);
                    added += member.text.len();
                }
            }
        }
        self.count(added);
    }

    fn rest(&mut self, node: &str, next: &Term<'_>) -> Result<(), WriteError> {
        let list = self
            .pending
            .last_mut()
            .filter(|last| matches!(&last.links, Links::Rest(last) if **last == *node))
            .ok_or(WriteError::List("rdf:rest follows rdf:first of its node"))?;
        match next {
            Term::Iri(iri) if iri.as_str() == Vocabulary::Nil.as_str() => {
                list.links = Links::Complete;
                list.text.push(b" )");
                self.count(2);
                Ok(())
            }
            Term::BlankNode(next) => {
                list.links = Links::First(next.label().into());
                Ok(())
            }
            _ => Err(WriteError::List("rdf:rest is a node or rdf:nil")),
        }
    }
}

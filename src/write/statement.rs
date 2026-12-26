//! Statements and lists.

use super::{
    WriteError,
    fragment::{Fragment, Inline, Links},
    level::{Level, Place},
    rope::Rope,
    spelling::{Role, Spelling},
};
use crate::{
    item::{Statement, StatementOrigin},
    term::Term,
    vocabulary::Vocabulary,
};

/// A term as it is written.
#[derive(Debug, Default)]
pub(super) struct Operand {
    /// The spelling, of a term that has one.
    pub(super) text: String,
    /// Otherwise the term itself.
    pub(super) inline: Option<Inline>,
    /// Its text. Without it the term is a part of an open statement.
    pub(super) rope: Option<Rope>,
}

impl Operand {
    pub(super) fn clear(&mut self) {
        self.text.clear();
        self.inline = None;
        self.rope = None;
    }

    const fn is_inline(&self) -> bool {
        self.inline.is_some()
    }

    /// Whether the term is written already, in an open statement.
    const fn is_used(&self) -> bool {
        self.inline.is_some() && self.rope.is_none()
    }

    /// Whether this is the term that an open statement has as `part`.
    fn continues(&self, part: &Self) -> bool {
        self.rope.is_none() && self.inline == part.inline && self.text == part.text
    }

    fn available(&self) -> Result<(), WriteError> {
        match &self.inline {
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
    pub(super) hub: Operand,
    pub(super) predicate: Operand,
    /// Whether `hub` is the object.
    inverse: bool,
    pub(super) text: Rope,
}

impl Standing {
    const fn is_inline(&self) -> bool {
        self.hub.is_inline() || self.predicate.is_inline()
    }
}

/// The parts of the statement at hand.
#[derive(Debug, Default)]
pub(super) struct Operands([Operand; 3]);

impl Level {
    pub(super) fn statement(
        &mut self,
        statement: &Statement<'_>,
        spelling: &Spelling,
        Operands([subject, predicate, object]): &mut Operands,
    ) -> Result<(), WriteError> {
        self.resolve(&statement.subject, subject)?;
        self.resolve(&statement.predicate, predicate)?;
        self.resolve(&statement.object, object)?;
        let inverse = (object.is_used() && !subject.is_used())
            || (statement.form.inverse && (object.is_inline() || predicate.is_inline()));
        let verb = if inverse { Role::Inverse } else { Role::Verb };
        for (term, role, operand) in [
            (&statement.subject, Role::Node, &mut *subject),
            (&statement.predicate, verb, &mut *predicate),
            (&statement.object, Role::Node, &mut *object),
        ] {
            if !operand.is_inline() {
                spelling.term(term, role, self.formula, &mut operand.text)?;
            }
        }
        let (hub, other) = if inverse {
            (object, subject)
        } else {
            (subject, object)
        };
        other.available()?;

        let alone = statement.origin == StatementOrigin::Written && !statement.form.nested;
        let (index, new_hub, new_predicate) = match self.continued(hub, predicate) {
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
            std::mem::swap(&mut self.open[index].hub, hub);
        }
        if new_predicate {
            predicate.available()?;
            let place = Place::Open(index);
            self.put(place, if new_hub { " " } else { self.semicolon() });
            if inverse {
                self.put(place, "is ");
            }
            self.put_operand(index, predicate);
            self.put(place, if inverse { " of " } else { " " });
            std::mem::swap(&mut self.open[index].predicate, predicate);
            self.open[index].inverse = inverse;
        } else {
            self.put(Place::Open(index), " , ");
        }
        self.put_operand(index, other);
        // Nothing continues a path, so its terms need not be kept.
        if statement.origin == StatementOrigin::Path && self.open[index].is_inline() {
            self.close(index);
        }
        Ok(())
    }

    /// The open statement that one with these parts continues.
    fn continued(&self, hub: &Operand, predicate: &Operand) -> Option<usize> {
        let candidates = if hub.is_used() || predicate.is_used() {
            0
        } else {
            self.open.len().saturating_sub(1)
        };
        (candidates..self.open.len()).rev().find(|index| {
            let open = &self.open[*index];
            hub.continues(&open.hub)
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
    pub(super) fn link(
        &mut self,
        statement: &Statement<'_>,
        spelling: &Spelling,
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
                    Role::Node,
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
            let separator = if continues { " " } else { "( " };
            list.links = rest;
            list.text.push_str(separator);
            added = separator.len();
            match member.rope.take() {
                Some(rope) => list.text.append(rope),
                None => {
                    list.text.push_str(&member.text);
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
                list.text.push_str(" )");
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

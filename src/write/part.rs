//! The parts of an open statement, to tell whether the next one goes on with
//! them.

use super::{fragment::Inline, text_eq::TextEq as _};
use crate::term::{FormulaId, Term, VariableKind};

/// What a name names.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum NameKind {
    Iri,
    /// A blank node of the formula that is written.
    BlankNode,
    /// `?x`.
    Quick,
    /// Any other term: the name is its spelling.
    #[default]
    Spelled,
}

/// A term by its own text, so that a statement which repeats it is told before
/// it is spelled.
#[derive(Clone, Copy, Debug)]
pub(super) struct NameRef<'a> {
    kind: NameKind,
    text: &'a [u8],
}

impl<'a> NameRef<'a> {
    /// The name of `term`, which stands in `formula`, if its text alone
    /// identifies it there.
    #[inline(always)]
    pub(super) fn of(term: &Term<'a>, formula: FormulaId) -> Option<Self> {
        let (kind, text) = match term {
            Term::Iri(iri) => (NameKind::Iri, iri.as_str()),
            Term::BlankNode(node) if node.formula() == formula => {
                (NameKind::BlankNode, node.label())
            }
            Term::Variable(variable)
                if variable.kind() == VariableKind::Quick && variable.scope().is_document() =>
            {
                (NameKind::Quick, variable.name())
            }
            _ => return None,
        };
        let text = text.as_bytes();
        Some(Self { kind, text })
    }

    /// A term that has no such name.
    pub(super) const fn spelled(text: &'a [u8]) -> Self {
        Self {
            kind: NameKind::Spelled,
            text,
        }
    }
}

/// An owned [`NameRef`]. It reuses its buffer.
#[derive(Debug, Default, Eq, PartialEq)]
struct Name {
    kind: NameKind,
    text: Vec<u8>,
}

/// A part of an open statement.
#[derive(Debug, Default, Eq, PartialEq)]
pub(super) struct Part {
    /// Its name, empty if it is inline.
    name: Name,
    pub(super) inline: Option<Inline>,
}

impl Part {
    /// Whether this is the term with this name.
    #[inline(always)]
    pub(super) fn is(&self, name: NameRef<'_>) -> bool {
        self.inline.is_none() && self.name.kind == name.kind && self.name.text.text_eq(name.text)
    }

    #[inline(always)]
    pub(super) fn set(&mut self, name: NameRef<'_>) {
        self.inline = None;
        self.name.kind = name.kind;
        self.name.text.clear();
        self.name.text.extend_from_slice(name.text);
    }

    pub(super) fn clear(&mut self) {
        self.set(NameRef::spelled(b""));
    }
}

//! The terms that open structures hold: a stack in one text buffer.

use rdf_structural_model::DatatypeOrigin;

use crate::{
    ReadError,
    term::{BlankNodeView, FormulaId, IriView, LiteralView, Term, VariableKind, VariableView},
    vocabulary::Vocabulary,
};

/// What a held term is. Its text is a range of the buffer.
#[derive(Clone, Copy, Debug)]
pub(super) enum Shape {
    Iri,
    Vocabulary(Vocabulary),
    Blank(FormulaId),
    Formula(FormulaId),
    Variable(VariableKind, FormulaId),
    /// The text is the lexical form.
    Literal(Vocabulary),
    /// The text is the lexical form up to `lexical` bytes, then the datatype.
    Typed {
        lexical: usize,
    },
    /// The text is the lexical form up to `lexical` bytes, then the tag.
    Tagged {
        lexical: usize,
    },
}

#[derive(Clone, Copy, Debug)]
struct Held {
    shape: Shape,
    start: usize,
    end: usize,
}

/// A stack of terms.
#[derive(Debug)]
pub(super) struct Terms {
    text: String,
    terms: Vec<Held>,
    /// The most bytes of text.
    limit: usize,
    /// How many blank nodes without a label there are so far.
    anonymous: u64,
}

impl Terms {
    pub(super) const fn new(limit: usize) -> Self {
        Self {
            text: String::new(),
            terms: Vec::new(),
            limit,
            anonymous: 0,
        }
    }

    pub(super) const fn len(&self) -> usize {
        self.terms.len()
    }

    /// The text of the term that is being pushed or is on top. Appending to it
    /// extends that term once [`Self::push`] or [`Self::retype`] follows.
    pub(super) const fn text_mut(&mut self) -> &mut String {
        &mut self.text
    }

    /// Pushes a term whose text was appended to the buffer before.
    pub(super) fn push(&mut self, shape: Shape) -> Result<(), ReadError> {
        let start = self.terms.last().map_or(0, |last| last.end);
        self.terms.push(Held {
            shape,
            start,
            end: self.text.len(),
        });
        self.check()
    }

    /// Pushes a blank node without a label.
    pub(super) fn push_anonymous(&mut self, formula: FormulaId) -> Result<(), ReadError> {
        use std::fmt::Write as _;
        self.anonymous += 1;
        // Writing to a string cannot fail.
        let _ = write!(self.text, "{}{}", BlankNodeView::ANONYMOUS, self.anonymous);
        self.push(Shape::Blank(formula))
    }

    /// The length of the top term's text.
    pub(super) fn top_length(&self) -> usize {
        self.terms.last().map_or(0, |top| top.end - top.start)
    }

    /// The top term's text.
    pub(super) fn top_text(&self) -> &str {
        self.terms
            .last()
            .map_or("", |top| &self.text[top.start..top.end])
    }

    /// Changes the top term, whose text grew by what was appended since.
    pub(super) fn retype(&mut self, shape: Shape) -> Result<(), ReadError> {
        if let Some(top) = self.terms.last_mut() {
            top.shape = shape;
            top.end = self.text.len();
        }
        self.check()
    }

    fn check(&self) -> Result<(), ReadError> {
        if self.text.len() > self.limit {
            return Err(ReadError::HeldTextLimit { limit: self.limit });
        }
        Ok(())
    }

    /// Drops all terms but the first `count`.
    pub(super) fn truncate(&mut self, count: usize) {
        self.terms.truncate(count);
        self.text
            .truncate(self.terms.last().map_or(0, |last| last.end));
    }

    /// Moves the top term down to `index`, and drops the terms between.
    pub(super) fn collapse(&mut self, index: usize) {
        let from = self.terms[index].start;
        if let Some(top) = self.terms.last().copied() {
            self.text.drain(from..top.start);
            self.terms.truncate(index);
            self.terms.push(Held {
                shape: top.shape,
                start: from,
                end: from + (top.end - top.start),
            });
        }
    }

    pub(super) fn get(&self, index: usize) -> Term<'_> {
        let held = self.terms[index];
        let text = &self.text[held.start..held.end];
        match held.shape {
            Shape::Iri => Term::Iri(IriView::new(text)),
            Shape::Vocabulary(iri) => Term::Iri(IriView::new(iri.as_str())),
            Shape::Blank(formula) => Term::BlankNode(BlankNodeView::new(formula, text)),
            Shape::Formula(formula) => Term::Formula(formula),
            Shape::Variable(kind, scope) => Term::Variable(VariableView::new(kind, text, scope)),
            Shape::Literal(datatype) => Term::Literal(LiteralView::typed(
                text,
                datatype.as_str(),
                DatatypeOrigin::Implied,
            )),
            Shape::Typed { lexical } => {
                let (lexical, datatype) = text.split_at(lexical);
                Term::Literal(LiteralView::typed(
                    lexical,
                    datatype,
                    DatatypeOrigin::Written,
                ))
            }
            Shape::Tagged { lexical } => {
                let (lexical, language) = text.split_at(lexical);
                Term::Literal(LiteralView::tagged(lexical, language))
            }
        }
    }
}

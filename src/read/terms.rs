//! The terms that open structures hold: a stack in one text buffer.

use iri_rfc3987::Iri;
use rdf_structural_model::DatatypeOrigin;

use crate::{
    ReadError,
    term::{BlankNodeView, FormulaId, IriView, LiteralView, Term, VariableKind, VariableView},
    vocabulary::{Vocabulary, VocabularyIris},
};

/// What a held term is. Its text is a range of the buffer, and its IRI, if it
/// has one, is on the stack of IRIs.
#[derive(Clone, Copy, Debug)]
pub(super) enum Shape {
    Iri,
    Vocabulary(Vocabulary),
    Blank(FormulaId),
    Formula(FormulaId),
    /// `?x`.
    QuickVariable,
    /// A variable whose name is the IRI.
    Quantified(VariableKind, FormulaId),
    /// The text is the lexical form.
    Literal(Vocabulary),
    /// The text is the lexical form, and the IRI the datatype.
    Typed,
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
    /// How many IRIs this term and those below have.
    iris: usize,
}

/// A stack of terms.
#[derive(Debug)]
pub(super) struct Terms {
    text: String,
    terms: Vec<Held>,
    /// Parsed, so that a caller can own one without parsing it again.
    iris: Vec<Iri<String>>,
    iri_bytes: usize,
    /// Buffers for the next IRIs.
    spare: Vec<String>,
    vocabulary: VocabularyIris,
    /// The most bytes of text and IRIs.
    limit: usize,
    /// How many blank nodes without a label there are so far.
    anonymous: u64,
}

impl Terms {
    /// The most buffers to keep, and the largest.
    const SPARE: usize = 4;
    const SPARE_BYTES: usize = 1 << 10;

    pub(super) fn new(limit: usize) -> Self {
        Self {
            text: String::new(),
            terms: Vec::new(),
            iris: Vec::new(),
            iri_bytes: 0,
            spare: Vec::new(),
            vocabulary: VocabularyIris::new(),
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
            iris: self.iris.len(),
        });
        self.check()
    }

    /// A string for the text of an IRI.
    pub(super) fn buffer(&mut self) -> String {
        self.spare.pop().unwrap_or_default()
    }

    /// Pushes a term that is `iri` or is named by it.
    pub(super) fn push_iri(&mut self, iri: Iri<String>, shape: Shape) -> Result<(), ReadError> {
        self.add_iri(iri);
        self.push(shape)
    }

    /// Makes the literal on top one with the datatype `iri`.
    pub(super) fn set_datatype(&mut self, iri: Iri<String>) -> Result<(), ReadError> {
        self.add_iri(iri);
        self.retype(Shape::Typed)
    }

    fn add_iri(&mut self, iri: Iri<String>) {
        self.iri_bytes += iri.as_str().len();
        self.iris.push(iri);
    }

    /// Drops all IRIs but the first `count`, and keeps some of the buffers.
    fn truncate_iris(&mut self, count: usize) {
        while self.iris.len() > count {
            if let Some(iri) = self.iris.pop() {
                self.iri_bytes -= iri.as_str().len();
                let buffer = iri.into_string();
                if self.spare.len() < Self::SPARE && buffer.capacity() <= Self::SPARE_BYTES {
                    self.spare.push(buffer);
                }
            }
        }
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

    /// Changes the top term, whose text grew by what was appended since.
    pub(super) fn retype(&mut self, shape: Shape) -> Result<(), ReadError> {
        if let Some(top) = self.terms.last_mut() {
            top.shape = shape;
            top.end = self.text.len();
            top.iris = self.iris.len();
        }
        self.check()
    }

    fn check(&self) -> Result<(), ReadError> {
        if self.text.len() + self.iri_bytes > self.limit {
            return Err(ReadError::HeldTextLimit { limit: self.limit });
        }
        Ok(())
    }

    /// Drops all terms but the first `count`.
    pub(super) fn truncate(&mut self, count: usize) {
        self.terms.truncate(count);
        let last = self.terms.last();
        let (end, iris) = last.map_or((0, 0), |last| (last.end, last.iris));
        self.text.truncate(end);
        self.truncate_iris(iris);
    }

    /// Moves the top term, which has no IRI, down to `index`, and drops the
    /// terms between.
    pub(super) fn collapse(&mut self, index: usize) {
        let from = self.terms[index].start;
        if let Some(top) = self.terms.last().copied() {
            self.text.drain(from..top.start);
            self.terms.truncate(index);
            let iris = self.terms.last().map_or(0, |last| last.iris);
            self.truncate_iris(iris);
            self.terms.push(Held {
                shape: top.shape,
                start: from,
                end: from + (top.end - top.start),
                iris,
            });
        }
    }

    /// A vocabulary IRI.
    pub(super) const fn vocabulary(&self, iri: Vocabulary) -> IriView<'_> {
        IriView::vocabulary(self.vocabulary.get(iri))
    }

    pub(super) fn get(&self, index: usize) -> Term<'_> {
        let held = self.terms[index];
        let text = &self.text[held.start..held.end];
        let iri = || &self.iris[held.iris - 1];
        match held.shape {
            Shape::Iri => Term::Iri(IriView::document(iri())),
            Shape::Vocabulary(iri) => Term::Iri(self.vocabulary(iri)),
            Shape::Blank(formula) => Term::BlankNode(BlankNodeView::new(formula, text)),
            Shape::Formula(formula) => Term::Formula(formula),
            Shape::QuickVariable => Term::Variable(VariableView::new(
                VariableKind::Quick,
                text,
                FormulaId::DOCUMENT,
            )),
            Shape::Quantified(kind, scope) => {
                Term::Variable(VariableView::new(kind, iri().as_str(), scope))
            }
            Shape::Literal(datatype) => Term::Literal(LiteralView::typed(
                text,
                self.vocabulary(datatype),
                DatatypeOrigin::Implied,
            )),
            Shape::Typed => Term::Literal(LiteralView::typed(
                text,
                IriView::document(iri()),
                DatatypeOrigin::Written,
            )),
            Shape::Tagged { lexical } => {
                let (lexical, language) = text.split_at(lexical);
                let datatype = self.vocabulary(Vocabulary::LangString);
                Term::Literal(LiteralView::tagged(lexical, language, datatype))
            }
        }
    }
}

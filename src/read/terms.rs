//! The terms that open structures hold: a stack in one text buffer.

use std::{fmt::NumBuffer, sync::Arc};

use iri_rfc3987::Iri;
use rdf_structural_model::{BaseDirection, DatatypeOrigin, LanguageTag};

use super::triples::{HeldTriple, TriplePlace};
use crate::{
    ReadError,
    term::{
        BlankNodeView, FormulaId, IriView, LiteralView, Term, TripleView, VariableKind,
        VariableView,
    },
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
    /// The text is the lexical form, and the tag on the stack of tags.
    Tagged(Option<BaseDirection>),
    /// A triple term. Its terms are among the parts, from `first` on. It
    /// stands `levels` high.
    Triple {
        first: usize,
        levels: u8,
    },
}

#[derive(Clone, Copy, Debug)]
struct Held {
    shape: Shape,
    start: usize,
    end: usize,
    /// How many IRIs this term and those below have.
    iris: usize,
    /// How many language tags, likewise.
    tags: usize,
}

/// A stack of terms.
#[derive(Debug)]
pub(super) struct Terms {
    text: String,
    terms: Vec<Held>,
    /// Parsed, so that a caller can own one without parsing it again.
    iris: Vec<Iri<String>>,
    iri_bytes: usize,
    tags: Vec<Arc<LanguageTag>>,
    /// The terms of triple terms, three for each.
    parts: Vec<Held>,
    /// Which terms of the stack are triple terms.
    folded: Vec<usize>,
    /// Buffers for the next IRIs.
    spare: Vec<String>,
    vocabulary: &'static VocabularyIris,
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
            tags: Vec::new(),
            parts: Vec::new(),
            folded: Vec::new(),
            spare: Vec::new(),
            vocabulary: VocabularyIris::shared(),
            limit,
            anonymous: 0,
        }
    }

    pub(super) const fn limit(&mut self, limit: usize) {
        self.limit = limit;
    }

    pub(super) const fn len(&self) -> usize {
        self.terms.len()
    }

    /// Where the text of the next term is appended, before [`Self::push`].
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
            tags: self.tags.len(),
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
        if let Some(top) = self.terms.last_mut() {
            top.shape = Shape::Typed;
            top.iris = self.iris.len();
        }
        self.check()
    }

    /// Gives the literal on top a language tag.
    pub(super) fn set_language(&mut self, tag: Arc<LanguageTag>, direction: Option<BaseDirection>) {
        self.tags.push(tag);
        if let Some(top) = self.terms.last_mut() {
            top.shape = Shape::Tagged(direction);
            top.tags = self.tags.len();
        }
    }

    fn add_iri(&mut self, iri: Iri<String>) {
        self.iri_bytes += iri.as_str().len();
        self.iris.push(iri);
    }

    /// Drops the IRIs and tags of terms that are gone, and keeps some of the
    /// buffers.
    fn truncate_names(&mut self) {
        let last = self.terms.last();
        let (count, tags) = last.map_or((0, 0), |last| (last.iris, last.tags));
        self.tags.truncate(tags);
        if !self.folded.is_empty() {
            self.truncate_parts();
        }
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

    /// Drops the parts of triple terms that are gone. Those of the topmost one
    /// left are the last.
    #[cold]
    fn truncate_parts(&mut self) {
        while self
            .folded
            .pop_if(|place| *place >= self.terms.len())
            .is_some()
        {}
        let top = self.folded.last().map(|place| self.terms[*place].shape);
        self.parts.truncate(match top {
            Some(Shape::Triple { first, .. }) => first + 3,
            _ => 0,
        });
    }

    /// Pushes a blank node without a label.
    pub(super) fn push_anonymous(&mut self, formula: FormulaId) -> Result<(), ReadError> {
        self.anonymous += 1;
        self.text.push_str(BlankNodeView::ANONYMOUS);
        self.text
            .push_str(self.anonymous.format_into(&mut NumBuffer::new()));
        self.push(Shape::Blank(formula))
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
        self.text
            .truncate(self.terms.last().map_or(0, |last| last.end));
        self.truncate_names();
    }

    /// Moves the top term, which has no IRI or tag, down to `index`, and drops the
    /// terms between.
    pub(super) fn collapse(&mut self, index: usize) {
        let from = self.terms[index].start;
        if let Some(top) = self.terms.last().copied() {
            self.text.drain(from..top.start);
            self.terms.truncate(index);
            self.truncate_names();
            self.terms.push(Held {
                shape: top.shape,
                start: from,
                end: from + (top.end - top.start),
                iris: self.iris.len(),
                tags: self.tags.len(),
            });
        }
    }

    /// Makes the three terms from `base` to the top one triple term. They are
    /// `reversed` if the object comes first.
    pub(super) fn fold(&mut self, base: usize, reversed: bool) -> Result<(), ReadError> {
        let levels = self.check_statement(base)?;
        let (first, start) = (self.parts.len(), self.terms[base].start);
        self.parts.extend(self.terms.drain(base..));
        // What was folded there belongs to the new term now.
        while self.folded.pop_if(|place| *place >= base).is_some() {}
        self.folded.push(base);
        if reversed {
            self.parts.swap(first, first + 2);
        }
        self.terms.push(Held {
            shape: Shape::Triple { first, levels },
            start,
            end: self.text.len(),
            iris: self.iris.len(),
            tags: self.tags.len(),
        });
        // Parts can be without text, so they count on their own.
        if self.parts.len() * size_of::<Held>() > self.limit {
            return Err(ReadError::HeldTextLimit { limit: self.limit });
        }
        Ok(())
    }

    /// How high a triple term of the terms from `base` on stands, if that is
    /// not too high.
    pub(super) fn check_statement(&self, base: usize) -> Result<u8, ReadError> {
        let deepest = self.terms[base..]
            .iter()
            .map(|term| match term.shape {
                Shape::Triple { levels, .. } => levels,
                _ => 0,
            })
            .max();
        match deepest.unwrap_or_default() + 1 {
            levels if usize::from(levels) > TripleView::DEEPEST => Err(ReadError::NestingLimit {
                limit: TripleView::DEEPEST,
            }),
            levels => Ok(levels),
        }
    }

    /// Moves the top term, which is no literal or triple term, to `index`, and
    /// drops those between.
    pub(super) fn lift(&mut self, index: usize) {
        let owns = match self.terms.as_slice() {
            [.., before, top] => top.iris > before.iris,
            _ => false,
        };
        let iri = if owns { self.iris.pop() } else { None };
        self.collapse(index);
        if let (Some(iri), Some(top)) = (iri, self.terms.last_mut()) {
            self.iris.push(iri);
            top.iris = self.iris.len();
        }
    }

    /// A vocabulary IRI.
    pub(super) const fn vocabulary(&self, iri: Vocabulary) -> IriView<'_> {
        IriView::borrowed(self.vocabulary.get(iri))
    }

    pub(super) fn get(&self, index: usize) -> Term<'_> {
        self.term(self.terms[index])
    }

    /// A term of a triple term.
    #[cold]
    pub(super) fn part(&self, index: usize) -> Term<'_> {
        self.term(self.parts[index])
    }

    #[inline(always)]
    fn term(&self, held: Held) -> Term<'_> {
        let text = &self.text[held.start..held.end];
        let iri = || &self.iris[held.iris - 1];
        match held.shape {
            Shape::Iri => Term::Iri(IriView::owned(iri())),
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
                IriView::owned(iri()),
                DatatypeOrigin::Written,
            )),
            Shape::Triple { first, .. } => {
                Term::Triple(HeldTriple::view(self, TriplePlace::Parts(first)))
            }
            Shape::Tagged(Some(direction)) => Term::Literal(LiteralView::directional(
                text,
                &self.tags[held.tags - 1],
                direction,
                self.vocabulary(Vocabulary::DirLangString),
            )),
            Shape::Tagged(None) => Term::Literal(LiteralView::tagged(
                text,
                &self.tags[held.tags - 1],
                self.vocabulary(Vocabulary::LangString),
            )),
        }
    }
}

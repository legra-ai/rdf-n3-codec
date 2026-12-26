//! The parser's parts.

use std::sync::Arc;

use rdf_structural_model::LanguageTag;

use super::{
    emit::{After, Emit},
    frame::{Frame, Role, Structure},
    places::Places,
    state::State,
};
use crate::{
    ReadError,
    item::Item,
    options::{Dialect, ReadOptions},
    quantifiers::Quantifiers,
    read::{keywords::Keywords, names::Names, terms::Terms},
    term::FormulaId,
};

/// All that is known of the document so far.
#[derive(Debug)]
pub(in crate::read) struct Parser {
    pub(super) options: ReadOptions,
    pub(super) state: State,
    /// The open structures, the innermost apart from the rest.
    pub(super) frame: Frame,
    pub(super) outer: Vec<Frame>,
    /// The innermost formula, and the one opened last.
    pub(super) formula: FormulaId,
    pub(super) last_formula: FormulaId,
    pub(super) terms: Terms,
    /// To do before anything else.
    pub(super) after: After,
    pub(super) names: Names,
    pub(super) keywords: Keywords,
    pub(super) quantifiers: Quantifiers,
    /// The label of the prefix being declared.
    pub(super) label: String,
    /// The language tag that was read last.
    pub(super) language: Option<Arc<LanguageTag>>,
    /// Where items are written, if the caller wants to know.
    pub(super) places: Option<Box<Places>>,
}

/// What a step did.
pub(super) struct Step {
    /// Whether the token is used up.
    pub(super) consumed: bool,
    pub(super) emit: Option<Emit>,
}

impl Step {
    /// The token is used up.
    pub(super) const NEXT: Self = Self {
        consumed: true,
        emit: None,
    };
    /// The token must be looked at again in the new state.
    pub(super) const AGAIN: Self = Self {
        consumed: false,
        emit: None,
    };
}

impl Parser {
    pub(in crate::read) fn new(options: ReadOptions) -> Self {
        Self {
            state: State::Statement,
            frame: Frame::new(Structure::Document, 0),
            outer: Vec::new(),
            formula: FormulaId::DOCUMENT,
            last_formula: FormulaId::DOCUMENT,
            terms: Terms::new(options.held_bytes()),
            after: After::Keep,
            names: Names::new(options.limits.prefixes, options.token_bytes()),
            keywords: Keywords::default(),
            quantifiers: Quantifiers::new(options.quantifiers, options.held_bytes()),
            label: String::new(),
            language: None,
            places: None,
            options,
        }
    }

    pub(in crate::read) const fn options_mut(&mut self) -> &mut ReadOptions {
        &mut self.options
    }

    pub(in crate::read) const fn names(&self) -> &Names {
        &self.names
    }

    pub(in crate::read) const fn names_mut(&mut self) -> &mut Names {
        &mut self.names
    }

    /// Prepares for the first token, once the options are final.
    pub(in crate::read) fn begin(&mut self) -> Result<(), ReadError> {
        self.quantifiers.limit(self.options.quantifiers);
        self.places = self.options.positions.then(|| Box::new(Places::new()));
        if self.options.implied_default_prefix {
            self.names.imply_default_prefix()?;
        }
        Ok(())
    }

    /// The item that `emit` stands for.
    pub(in crate::read) fn lend(&self, emit: Emit) -> Option<Item<'_>> {
        emit.lend(&self.terms)
    }

    pub(super) fn open(&mut self, structure: Structure) -> Result<(), ReadError> {
        if self.outer.len() >= self.options.nesting {
            return Err(ReadError::NestingLimit {
                limit: self.options.nesting,
            });
        }
        self.outer.push(self.frame);
        self.frame = Frame::new(structure, self.terms.len());
        Ok(())
    }

    pub(super) fn close(&mut self) {
        if let Some(frame) = self.outer.pop() {
            self.frame = frame;
        }
    }

    pub(super) fn expect_item(&mut self, role: Role) {
        self.frame.role = role;
        self.state = State::Item;
    }

    /// Refuses older syntax and that of RDF 1.2, if the caller wants only the
    /// current grammar.
    pub(super) const fn extended(&self, syntax: &'static str) -> Result<(), ReadError> {
        match self.options.dialect {
            Dialect::Extended => Ok(()),
            Dialect::Current => Err(ReadError::Unsupported(syntax)),
        }
    }

    /// The token's bytes as text.
    pub(in crate::read) fn text(bytes: &[u8]) -> Result<&str, ReadError> {
        std::str::from_utf8(bytes).map_err(|_| ReadError::Syntax("UTF-8"))
    }
}

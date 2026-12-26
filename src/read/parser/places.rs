//! Where items are written in the document, for callers that ask.

use rdf_structural_model::DocumentPosition;

use super::{
    Emit, Parser,
    core::Step,
    state::{Directive, Naming, State},
};
use crate::{
    item::StatementOrigin,
    read::{
        lexeme::{Kind, Lexeme},
        window::Window,
    },
};

/// What is known of the places in one open structure.
#[derive(Clone, Copy, Debug)]
struct Level {
    /// The verb in force, or the parenthesis that opens a list.
    verb: DocumentPosition,
    /// The path operator, `<<`, `~` or `{|` read last.
    path: DocumentPosition,
}

impl Level {
    const fn at(position: DocumentPosition) -> Self {
        Self {
            verb: position,
            path: position,
        }
    }
}

/// The places that items may still need.
#[derive(Debug)]
pub(super) struct Places {
    /// The innermost structure, and those around it.
    level: Level,
    // bounded: as deep as the nesting limit allows.
    outer: Vec<Level>,
    /// The token that was located last. Lines are counted on from here.
    token: DocumentPosition,
    /// Where the item lent last is written.
    item: Option<DocumentPosition>,
}

impl Places {
    pub(super) const fn new() -> Self {
        Self {
            level: Level::at(DocumentPosition::START),
            outer: Vec::new(),
            token: DocumentPosition::START,
            item: None,
        }
    }

    /// Accounts for the step that the parser took from `state` with `token`,
    /// which `window` has not consumed yet. `depth` structures are now open
    /// around the innermost.
    ///
    /// It is one call after the step, and never inlined, to cost callers
    /// that do not ask for places no more than one test for each token.
    #[cold]
    #[inline(never)]
    pub(super) fn track(
        &mut self,
        state: State,
        token: Lexeme,
        window: &Window,
        step: &Step,
        depth: usize,
    ) {
        if Self::matter(state, token.kind) {
            self.locate(state, token.kind, window);
        }
        if let Some(emit) = &step.emit {
            self.found(emit);
        }
        self.follow(depth);
    }

    /// Whether an item may be written at a token of this kind.
    const fn matter(state: State, kind: Kind) -> bool {
        matches!(
            state,
            State::Verb(_) | State::Directive(Directive::Quantified(_))
        ) || matches!(
            kind,
            Kind::OpenFormula
                | Kind::CloseFormula
                | Kind::OpenList
                | Kind::Forward
                | Kind::Backward
                | Kind::OpenReified
                | Kind::OpenAnnotation
                | Kind::Tilde
        )
    }

    fn locate(&mut self, state: State, kind: Kind, window: &Window) {
        self.token = window.position_after(self.token);
        match (state, kind) {
            (State::Verb(_), _) => self.level.verb = self.token,
            (State::AfterItem, Kind::Forward | Kind::Backward)
            | (State::AfterObject, Kind::OpenAnnotation)
            | (State::AfterObject | State::Naming(Naming::AfterTriple), Kind::Tilde) => {
                self.level.path = self.token
            }
            _ => {}
        }
    }

    /// The parser found `emit` in the innermost structure.
    pub(super) const fn found(&mut self, emit: &Emit) {
        self.item = Some(match emit {
            Emit::FormulaStart { .. } | Emit::FormulaEnd { .. } | Emit::Quantifier(_) => self.token,
            Emit::Statement { origin, .. } => match origin {
                StatementOrigin::Written | StatementOrigin::List => self.level.verb,
                StatementOrigin::Path | StatementOrigin::Reification => self.level.path,
            },
        });
    }

    /// Follows the parser into a structure or out of it. A step opens or
    /// closes at most one.
    fn follow(&mut self, depth: usize) {
        if depth > self.outer.len() {
            self.outer.push(self.level);
            self.level = Level::at(self.token);
        } else if depth < self.outer.len()
            && let Some(level) = self.outer.pop()
        {
            self.level = level;
        }
    }
}

impl Parser {
    /// Where the item found last is written, if the caller asked for places.
    pub(in crate::read) fn item_position(&self) -> Option<DocumentPosition> {
        self.places.as_deref().and_then(|places| places.item)
    }
}

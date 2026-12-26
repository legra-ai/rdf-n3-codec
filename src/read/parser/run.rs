//! The loop over tokens.

use super::{
    Emit, Parser,
    core::Step,
    emit::After,
    frame::{Role, Structure},
    state::State,
};
use crate::{
    ReadError,
    read::{
        lexeme::{Kind, Lexeme},
        window::Window,
    },
};

/// Why the parser stopped for now.
#[derive(Debug)]
pub(in crate::read) enum Progress<T> {
    Item(T),
    /// More input is needed.
    Input,
    /// The document is complete.
    End,
}

impl Parser {
    /// Goes on until there is something to say.
    pub(in crate::read) fn run(
        &mut self,
        window: &mut Window,
    ) -> Result<Progress<Emit>, ReadError> {
        std::mem::replace(&mut self.after, After::Keep).apply(&mut self.terms);
        loop {
            if self.state == State::ItemComplete {
                if let Some(emit) = self.complete_item()? {
                    if let Some(places) = &mut self.places {
                        places.found(&emit);
                    }
                    return Ok(Progress::Item(emit));
                }
                continue;
            }
            let mode = self.state.mode(self.frame.role == Role::Object);
            let Some(token) = window.peek(mode)? else {
                return Ok(Progress::Input);
            };
            if token.kind == Kind::End && self.state == State::Statement {
                return self.end();
            }
            let state = self.state;
            let step = self.step(token, window.bytes(token))?;
            if let Some(places) = &mut self.places {
                places.track(state, token, window, &step, self.outer.len());
            }
            if step.consumed {
                window.consume(token);
            }
            if let Some(emit) = step.emit {
                return Ok(Progress::Item(emit));
            }
        }
    }

    /// The input ends where a statement could start.
    pub(super) const fn end<T>(&self) -> Result<Progress<T>, ReadError> {
        match self.frame.structure {
            Structure::Document => Ok(Progress::End),
            _ => Err(ReadError::Syntax("'}'")),
        }
    }

    /// The readers of items and of tokens both call this. It is inlined, with the
    /// methods that it calls, so that neither pays for the other.
    #[inline(always)]
    pub(super) fn step(&mut self, token: Lexeme, bytes: &[u8]) -> Result<Step, ReadError> {
        match self.state {
            State::Statement => self.statement(token.kind, bytes),
            State::Directive(directive) => self.directive(directive, token.kind, bytes),
            State::Item => self.item(token.kind, bytes),
            State::AfterString => self.after_string(token.kind, bytes),
            State::Datatype => self.datatype(token.kind, bytes),
            State::AfterItem => self.after_item(token.kind),
            State::Bracket => self.bracket(token.kind, bytes),
            State::BracketName => self.bracket_name(token.kind, bytes),
            State::Verb(after) => self.verb(after, token.kind, bytes),
            State::Of => self.of(token.kind, bytes),
            State::AfterObject => self.after_object(token.kind),
            State::Member => self.member(token.kind),
            State::Naming(naming) => self.naming(naming, token.kind, bytes),
            // [`Self::run`] completes it before it looks at a token.
            State::ItemComplete => Ok(Step::AGAIN),
        }
    }
}

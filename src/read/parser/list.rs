//! Lists, as chains of `rdf:first` and `rdf:rest`.

use super::{
    Emit, Parser,
    core::Step,
    emit::{After, Place},
    frame::{Members, Role, Structure},
    state::State,
};
use crate::{
    ReadError,
    item::{StatementForm, StatementOrigin},
    read::{lexeme::Kind, terms::Shape},
    vocabulary::Vocabulary,
};

impl Parser {
    /// The node of the member in progress or completed last. The head stays at
    /// the frame's base; a later node is above it.
    const fn current_node(&self) -> usize {
        match self.frame.structure {
            Structure::List(Members::Many) => self.frame.base + 1,
            _ => self.frame.base,
        }
    }

    /// The member on top of the stack is complete.
    pub(super) fn complete_member(&mut self) -> Step {
        let node = self.current_node();
        if self.frame.structure == Structure::List(Members::None) {
            self.frame.structure = Structure::List(Members::One);
        }
        self.after = After::Truncate(node + 1);
        self.state = State::Member;
        self.list_statement(node, Vocabulary::First, Place::Stack(node + 1), false)
    }

    #[inline(always)]
    pub(super) fn member(&mut self, kind: Kind) -> Result<Step, ReadError> {
        let node = self.current_node();
        match (kind, self.frame.structure) {
            (Kind::CloseList, Structure::List(Members::None)) => {
                self.terms.truncate(self.frame.base);
                self.terms.push(Shape::Vocabulary(Vocabulary::Nil))?;
                self.close();
                self.state = State::ItemComplete;
                Ok(Step::NEXT)
            }
            (Kind::CloseList, _) => {
                self.after = After::Truncate(self.frame.base + 1);
                self.close();
                self.state = State::ItemComplete;
                let nil = Place::Vocabulary(Vocabulary::Nil);
                Ok(self.list_statement(node, Vocabulary::Rest, nil, true))
            }
            (Kind::End, _) => Err(ReadError::Syntax(self.closing())),
            (_, Structure::List(Members::None)) => {
                self.expect_item(Role::Member);
                Ok(Step::AGAIN)
            }
            _ => {
                self.terms.push_anonymous(self.formula)?;
                self.after = After::Collapse(self.frame.base + 1);
                self.frame.structure = Structure::List(Members::Many);
                self.expect_item(Role::Member);
                let next = Place::Stack(node + 1);
                Ok(self.list_statement(node, Vocabulary::Rest, next, false))
            }
        }
    }

    fn list_statement(
        &self,
        node: usize,
        predicate: Vocabulary,
        object: Place,
        consumed: bool,
    ) -> Step {
        Step {
            consumed,
            emit: Some(Emit::Statement {
                terms: [Place::Stack(node), Place::Vocabulary(predicate), object],
                formula: self.formula,
                origin: StatementOrigin::List,
                form: StatementForm::default(),
            }),
        }
    }
}

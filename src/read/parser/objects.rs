//! Objects, and what follows them.

use super::{
    Emit, Parser,
    core::Step,
    emit::{After, Place},
    frame::{Role, Structure},
    state::{State, VerbAfter},
};
use crate::{
    ReadError,
    item::{StatementForm, StatementOrigin},
    read::lexeme::Kind,
};

impl Parser {
    /// The object on top of the stack completes a statement.
    pub(super) fn complete_object(&mut self) -> Step {
        let base = self.frame.base;
        let (subject, object) = if self.frame.reversed {
            (base + 2, base)
        } else {
            (base, base + 2)
        };
        self.after = After::Truncate(base + 2);
        self.state = State::AfterObject;
        Step {
            consumed: false,
            emit: Some(Emit::Statement {
                terms: [subject, base + 1, object].map(Place::Stack),
                formula: self.formula,
                origin: StatementOrigin::Written,
                form: StatementForm {
                    inverse: self.frame.reversed,
                    nested: matches!(self.frame.structure, Structure::PropertyList(_)),
                },
            }),
        }
    }

    pub(super) fn after_object(&mut self, kind: Kind) -> Result<Step, ReadError> {
        match kind {
            Kind::Comma => self.expect_item(Role::Object),
            Kind::Semicolon => {
                self.terms.truncate(self.frame.base + 1);
                self.state = State::Verb(VerbAfter::Semicolon);
            }
            Kind::Dot | Kind::CloseFormula | Kind::CloseBracket => {
                return self.end_properties(kind);
            }
            _ => return Err(ReadError::Syntax("',', ';' or the end of the statement")),
        }
        Ok(Step::NEXT)
    }
}

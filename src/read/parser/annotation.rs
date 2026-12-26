//! Reifiers and annotations: `~ :r` and `{| … |}` after a statement, and `~ :r`
//! in a reified triple.

use super::{
    Emit, Parser,
    core::Step,
    emit::{After, Place},
    frame::{Frame, Role, Structure},
    state::{Naming, State, VerbAfter},
};
use crate::{
    ReadError,
    item::{StatementForm, StatementOrigin},
    read::{keywords::Word, lexeme::Kind},
    vocabulary::Vocabulary,
};

impl Parser {
    /// In one place, to cost documents without RDF 1.2 nothing.
    #[cold]
    #[inline(never)]
    pub(super) fn naming(
        &mut self,
        naming: Naming,
        kind: Kind,
        bytes: &[u8],
    ) -> Result<Step, ReadError> {
        match naming {
            Naming::AfterTriple => self.after_triple(kind),
            Naming::Reifier => self.reifier(kind, bytes),
            Naming::AfterReifier => self.after_reifier(kind),
        }
    }

    /// `~` or `{|` right after a statement, whose terms are still on the stack.
    #[cold]
    pub(super) fn annotate(&mut self, kind: Kind) -> Result<Step, ReadError> {
        self.extended("RDF 1.2 annotations")?;
        self.terms.check_statement(self.frame.base)?;
        if kind == Kind::Tilde {
            self.state = State::Naming(Naming::Reifier);
            return Ok(Step::NEXT);
        }
        self.unnamed_reifier()
    }

    /// The name after `~`, which may be left out.
    #[cold]
    pub(super) fn reifier(&mut self, kind: Kind, bytes: &[u8]) -> Result<Step, ReadError> {
        let named = match kind {
            Kind::Iri
            | Kind::Name { .. }
            | Kind::Blank
            | Kind::QuickVariable
            | Kind::OpenBracket => true,
            Kind::Word => self.keywords.meaning(Self::text(bytes)?) == Word::Name,
            _ => false,
        };
        if !named {
            return self.unnamed_reifier();
        }
        self.expect_item(Role::Reifier);
        Ok(Step::AGAIN)
    }

    /// The reifier is a new blank node.
    #[cold]
    pub(super) fn unnamed_reifier(&mut self) -> Result<Step, ReadError> {
        self.frame.role = Role::Reifier;
        self.terms.push_anonymous(self.formula)?;
        Ok(self.complete_reifier())
    }

    /// The reifier is on top of the stack, above the triple.
    #[cold]
    pub(super) fn complete_reifier(&mut self) -> Step {
        let base = self.frame.base;
        let (reifier, triple) = match self.frame.structure {
            Structure::Triple(_) => (base + 1, Place::Stack(base)),
            _ => {
                let reversed = self.frame.reversed;
                (base + 3, Place::Triple { base, reversed })
            }
        };
        self.after = After::Keep;
        self.state = State::Naming(Naming::AfterReifier);
        Step {
            consumed: false,
            emit: Some(Emit::Statement {
                terms: [
                    Place::Stack(reifier),
                    Place::Vocabulary(Vocabulary::Reifies),
                    triple,
                ],
                formula: self.formula,
                origin: StatementOrigin::Reification,
                form: StatementForm::default(),
            }),
        }
    }

    #[cold]
    pub(super) fn after_reifier(&mut self, kind: Kind) -> Result<Step, ReadError> {
        match (kind, self.frame.structure) {
            (Kind::CloseReified, Structure::Triple(_)) => {
                self.close_reified();
                Ok(Step::NEXT)
            }
            (_, Structure::Triple(_)) => Err(ReadError::Syntax("'>>'")),
            (Kind::OpenAnnotation, _) => {
                self.open(Structure::Annotation)?;
                // The reifier, on top of the stack, is the subject.
                self.frame = Frame::new(Structure::Annotation, self.terms.len() - 1);
                self.state = State::Verb(VerbAfter::Named);
                Ok(Step::NEXT)
            }
            _ => {
                self.terms.truncate(self.frame.base + 3);
                self.state = State::AfterObject;
                Ok(Step::AGAIN)
            }
        }
    }

    /// `|}`: what follows is about the annotated statement again.
    #[cold]
    pub(super) fn close_annotation(&mut self) {
        self.terms.truncate(self.frame.base);
        self.close();
        self.state = State::AfterObject;
    }
}

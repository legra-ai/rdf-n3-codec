//! Triple terms `<<( … )>>` and reified triples `<< … >>`.

use super::{
    Parser,
    core::Step,
    frame::{Role, Structure, Triple},
    state::{Naming, State},
};
use crate::{ReadError, read::lexeme::Kind};

impl Parser {
    /// `<<(` or `<<`.
    #[cold]
    pub(super) fn open_triple(&mut self, triple: Triple) -> Result<Step, ReadError> {
        self.extended(match triple {
            Triple::Term => "RDF 1.2 triple terms",
            Triple::Reified => "RDF 1.2 reified triples",
        })?;
        if triple == Triple::Reified && self.frame.structure == Structure::Triple(Triple::Term) {
            return Err(ReadError::Syntax("no reified triple in a triple term"));
        }
        self.open(Structure::Triple(triple))?;
        self.expect_item(Role::Subject);
        Ok(Step::NEXT)
    }

    /// Refuses a term that N3 has and the triples of RDF 1.2 have not. It would
    /// need statements of its own, or could not be written a second time.
    pub(super) fn plain(&self, syntax: &'static str) -> Result<(), ReadError> {
        if self.frame.is_plain() {
            return Err(ReadError::Unsupported(syntax));
        }
        Ok(())
    }

    /// The three terms on top of the stack are complete, and become one.
    #[cold]
    pub(super) fn complete_triple(&mut self) -> Result<Step, ReadError> {
        self.terms.fold(self.frame.base, self.frame.reversed)?;
        self.state = State::Naming(Naming::AfterTriple);
        Ok(Step::AGAIN)
    }

    #[cold]
    pub(super) fn after_triple(&mut self, kind: Kind) -> Result<Step, ReadError> {
        match (kind, self.frame.structure) {
            (Kind::CloseTriple, Structure::Triple(Triple::Term)) => {
                self.close();
                self.state = State::ItemComplete;
                Ok(Step::NEXT)
            }
            (Kind::Tilde, Structure::Triple(Triple::Reified)) => {
                self.state = State::Naming(Naming::Reifier);
                Ok(Step::NEXT)
            }
            (Kind::CloseReified, Structure::Triple(Triple::Reified)) => self.unnamed_reifier(),
            _ => Err(ReadError::Syntax(self.closing())),
        }
    }

    /// `>>`: the reifier becomes the item on top of the stack.
    #[cold]
    pub(super) fn close_reified(&mut self) {
        self.terms.lift(self.frame.base);
        self.close();
        self.state = State::ItemComplete;
    }
}

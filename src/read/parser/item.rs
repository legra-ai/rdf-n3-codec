//! Path items, and the paths they make.

use iri_rfc3987::Iri;

use super::{
    Emit, Parser,
    core::Step,
    emit::{After, Place},
    frame::{Direction, Members, Role, Structure, Subject, Triple},
    state::{State, VerbAfter},
};
use crate::{
    ReadError,
    item::{StatementForm, StatementOrigin},
    read::{
        keywords::{Keyword, Word},
        lexeme::Kind,
        terms::Shape,
    },
    vocabulary::Vocabulary,
};

impl Parser {
    #[inline(always)]
    pub(super) fn item(&mut self, kind: Kind, bytes: &[u8]) -> Result<Step, ReadError> {
        match kind {
            Kind::Iri | Kind::Name { .. } => self.push_iri(kind, bytes)?,
            Kind::Word => match self.keywords.meaning(Self::text(bytes)?) {
                Word::Keyword(Keyword::True | Keyword::False) => self.push_boolean(bytes)?,
                Word::Name => self.push_iri(kind, bytes)?,
                _ => return Err(ReadError::Syntax("a term")),
            },
            Kind::AtWord => match Keyword::parse(Self::text(&bytes[1..])?) {
                Some(Keyword::True | Keyword::False) => {
                    self.extended("'@' before a keyword")?;
                    self.push_boolean(&bytes[1..])?;
                }
                _ => return Err(ReadError::Syntax("a term")),
            },
            Kind::Blank => {
                self.terms.text_mut().push_str(Self::text(&bytes[2..])?);
                self.terms.push(Shape::Blank(self.formula))?;
            }
            Kind::QuickVariable => self.push_quick_variable(Self::text(&bytes[1..])?)?,
            Kind::ShortString | Kind::LongString => {
                self.push_string(kind, bytes)?;
                self.state = State::AfterString;
                return Ok(Step::NEXT);
            }
            Kind::Number(datatype) => {
                self.terms.text_mut().push_str(Self::text(bytes)?);
                self.terms.push(Shape::Literal(datatype))?;
            }
            Kind::OpenFormula => {
                self.plain("formulas in triple terms")?;
                return self.open_formula();
            }
            Kind::OpenTriple => return self.open_triple(Triple::Term),
            Kind::OpenReified => return self.open_triple(Triple::Reified),
            Kind::OpenBracket => {
                self.open(Structure::PropertyList(Subject::Blank))?;
                self.state = State::Bracket;
                return Ok(Step::NEXT);
            }
            Kind::OpenList => {
                self.plain("lists in triple terms")?;
                self.open(Structure::List(Members::None))?;
                self.terms.push_anonymous(self.formula)?;
                self.state = State::Member;
                return Ok(Step::NEXT);
            }
            _ => return Err(ReadError::Syntax("a term")),
        }
        Ok(Step {
            consumed: true,
            emit: self.complete_item()?,
        })
    }

    /// Pushes the IRI of a reference, a name, or a word that is a name, or the
    /// variable that a quantifier made of it.
    pub(super) fn push_iri(&mut self, kind: Kind, bytes: &[u8]) -> Result<(), ReadError> {
        let iri = self.iri(kind, bytes)?;
        let shape = match self.quantifiers.get(iri.as_str()) {
            Some((kind, scope)) => Shape::Quantified(kind, scope),
            None => Shape::Iri,
        };
        self.terms.push_iri(iri, shape)
    }

    /// Such an IRI itself.
    pub(super) fn iri(&mut self, kind: Kind, bytes: &[u8]) -> Result<Iri<String>, ReadError> {
        let text = Self::text(bytes)?;
        let buffer = self.terms.buffer();
        match kind {
            Kind::Iri => self.names.reference(&text[1..text.len() - 1], buffer),
            Kind::Name { colon } => self
                .names
                .expand(&text[..colon], &text[colon + 1..], buffer),
            Kind::Word if self.keywords.meaning(text) == Word::Name => {
                self.names.expand("", text, buffer)
            }
            _ => Err(ReadError::Syntax("an IRI")),
        }
    }

    fn push_quick_variable(&mut self, name: &str) -> Result<(), ReadError> {
        self.names.append_local(name, self.terms.text_mut())?;
        self.terms.push(Shape::QuickVariable)
    }

    fn push_boolean(&mut self, bytes: &[u8]) -> Result<(), ReadError> {
        self.terms.text_mut().push_str(Self::text(bytes)?);
        self.terms.push(Shape::Literal(Vocabulary::Boolean))
    }

    /// The item on top of the stack is complete, and with it a step of a path.
    pub(super) fn complete_item(&mut self) -> Result<Option<Emit>, ReadError> {
        self.state = State::AfterItem;
        let Some(direction) = self.frame.path.take() else {
            return Ok(None);
        };
        self.terms.push_anonymous(self.formula)?;
        let node = self.terms.len() - 1;
        let (from, step) = (node - 2, node - 1);
        let (subject, object) = match direction {
            Direction::Forward => (from, node),
            Direction::Backward => (node, from),
        };
        self.after = After::Collapse(from);
        Ok(Some(Emit::Statement {
            terms: [subject, step, object].map(Place::Stack),
            formula: self.formula,
            origin: StatementOrigin::Path,
            form: StatementForm::default(),
        }))
    }

    pub(super) fn after_item(&mut self, kind: Kind) -> Result<Step, ReadError> {
        self.frame.path = match kind {
            Kind::Forward => Some(Direction::Forward),
            Kind::Backward => Some(Direction::Backward),
            _ => return self.complete_expression(),
        };
        self.plain("paths in triple terms")?;
        self.state = State::Item;
        Ok(Step::NEXT)
    }

    /// The expression on top of the stack is complete, which the token after
    /// it shows.
    fn complete_expression(&mut self) -> Result<Step, ReadError> {
        match self.frame.role {
            Role::Subject => self.state = State::Verb(VerbAfter::Subject),
            Role::Predicate => self.expect_item(Role::Object),
            Role::PredicateOf => self.state = State::Of,
            Role::Object => {
                return match self.frame.structure {
                    Structure::Triple(_) => self.complete_triple(),
                    _ => Ok(self.complete_object()),
                };
            }
            Role::Reifier => return Ok(self.complete_reifier()),
            Role::Member => return Ok(self.complete_member()),
        }
        Ok(Step::AGAIN)
    }
}

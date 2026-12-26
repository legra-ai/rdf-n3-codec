//! Verbs and property lists.

use super::{
    Parser,
    core::Step,
    frame::{Frame, Role, Structure, Subject, Triple},
    state::{State, VerbAfter},
};
use crate::{
    ReadError,
    options::ImpliedBy,
    read::{
        keywords::{Keyword, Word},
        lexeme::Kind,
        terms::Shape,
    },
    vocabulary::Vocabulary,
};

impl Parser {
    #[inline(always)]
    pub(super) fn verb(
        &mut self,
        after: VerbAfter,
        kind: Kind,
        bytes: &[u8],
    ) -> Result<Step, ReadError> {
        self.frame.reversed = false;
        match kind {
            Kind::Semicolon if after == VerbAfter::Semicolon => return Ok(Step::NEXT),
            Kind::Dot | Kind::CloseFormula
                if matches!(after, VerbAfter::Subject | VerbAfter::Semicolon) =>
            {
                return self.end_properties(kind);
            }
            Kind::CloseBracket if matches!(after, VerbAfter::Bracket | VerbAfter::Semicolon) => {
                return self.end_properties(kind);
            }
            Kind::CloseAnnotation if after == VerbAfter::Semicolon => {
                return self.end_properties(kind);
            }
            Kind::Equals => self.verb_iri(Vocabulary::SameAs)?,
            Kind::Implies => self.verb_iri(Vocabulary::Implies)?,
            Kind::ImpliedBy => match self.options.implied_by {
                ImpliedBy::ImpliedBy => self.verb_iri(Vocabulary::ImpliedBy)?,
                ImpliedBy::ReversedImplies => {
                    self.frame.reversed = true;
                    self.verb_iri(Vocabulary::Implies)?;
                }
            },
            Kind::Inverse => {
                self.frame.reversed = true;
                self.expect_item(Role::Predicate);
            }
            Kind::Word => match self.keywords.meaning(Self::text(bytes)?) {
                Word::Keyword(keyword) => return self.verb_keyword(keyword),
                Word::Name => return Ok(self.predicate()),
                Word::Unknown => return Err(ReadError::Syntax("a verb")),
            },
            Kind::AtWord => {
                self.extended("'@' before a keyword")?;
                return match Keyword::parse(Self::text(&bytes[1..])?) {
                    Some(keyword) => self.verb_keyword(keyword),
                    None => Err(ReadError::Syntax("a verb")),
                };
            }
            Kind::Dot
            | Kind::Semicolon
            | Kind::Comma
            | Kind::CloseFormula
            | Kind::CloseBracket
            | Kind::CloseList
            | Kind::CloseTriple
            | Kind::CloseReified
            | Kind::OpenAnnotation
            | Kind::CloseAnnotation
            | Kind::Tilde
            | Kind::End => return Err(ReadError::Syntax("a verb")),
            _ => return Ok(self.predicate()),
        }
        Ok(Step::NEXT)
    }

    fn verb_keyword(&mut self, keyword: Keyword) -> Result<Step, ReadError> {
        match keyword {
            Keyword::A => self.verb_iri(Vocabulary::Type)?,
            Keyword::Has => self.expect_item(Role::Predicate),
            Keyword::Is => {
                self.frame.reversed = true;
                self.expect_item(Role::PredicateOf);
            }
            Keyword::True | Keyword::False => return Ok(self.predicate()),
            _ => return Err(ReadError::Syntax("a verb")),
        }
        Ok(Step::NEXT)
    }

    /// The verb is an expression that starts with the current token.
    fn predicate(&mut self) -> Step {
        self.expect_item(Role::Predicate);
        Step::AGAIN
    }

    /// The verb is a symbol or `a`.
    fn verb_iri(&mut self, iri: Vocabulary) -> Result<(), ReadError> {
        self.terms.push(Shape::Vocabulary(iri))?;
        self.expect_item(Role::Object);
        Ok(())
    }

    #[inline(always)]
    pub(super) fn of(&mut self, kind: Kind, bytes: &[u8]) -> Result<Step, ReadError> {
        let of = match kind {
            Kind::Word => self.keywords.meaning(Self::text(bytes)?) == Word::Keyword(Keyword::Of),
            Kind::AtWord => {
                self.extended("'@' before a keyword")?;
                Keyword::parse(Self::text(&bytes[1..])?) == Some(Keyword::Of)
            }
            _ => false,
        };
        if !of {
            return Err(ReadError::Syntax("'of'"));
        }
        self.expect_item(Role::Object);
        Ok(Step::NEXT)
    }

    /// After `[`: `id` names the subject; without it the subject is a new
    /// blank node.
    pub(super) fn bracket(&mut self, kind: Kind, bytes: &[u8]) -> Result<Step, ReadError> {
        if kind != Kind::CloseBracket && self.outer.last().is_some_and(Frame::is_plain) {
            return Err(ReadError::Unsupported("property lists in triple terms"));
        }
        if kind == Kind::Word
            && self.keywords.meaning(Self::text(bytes)?) == Word::Keyword(Keyword::Id)
        {
            self.frame.structure = Structure::PropertyList(Subject::Iri);
            self.state = State::BracketName;
            return Ok(Step::NEXT);
        }
        self.terms.push_anonymous(self.formula)?;
        self.state = State::Verb(VerbAfter::Bracket);
        Ok(Step::AGAIN)
    }

    pub(super) fn bracket_name(&mut self, kind: Kind, bytes: &[u8]) -> Result<Step, ReadError> {
        self.push_iri(kind, bytes)?;
        self.state = State::Verb(VerbAfter::Named);
        Ok(Step::NEXT)
    }

    /// `.`, `}` or `]` where another verb could have been.
    pub(super) fn end_properties(&mut self, kind: Kind) -> Result<Step, ReadError> {
        match (kind, self.frame.structure) {
            (Kind::Dot, Structure::Document | Structure::Formula { .. }) => {
                self.terms.truncate(self.frame.base);
                self.frame.role = Role::Subject;
                self.state = State::Statement;
                Ok(Step::NEXT)
            }
            (Kind::CloseFormula, Structure::Formula { parent }) => self.close_formula(parent),
            (Kind::CloseBracket, Structure::PropertyList(_)) => {
                // The subject stays: it is the item that the brackets make.
                self.terms.truncate(self.frame.base + 1);
                self.close();
                self.state = State::ItemComplete;
                Ok(Step::NEXT)
            }
            (Kind::CloseAnnotation, Structure::Annotation) => {
                self.close_annotation();
                Ok(Step::NEXT)
            }
            _ => Err(ReadError::Syntax(self.closing())),
        }
    }

    /// What ends the innermost structure.
    pub(super) const fn closing(&self) -> &'static str {
        match self.frame.structure {
            Structure::Document => "'.'",
            Structure::Formula { .. } => "'.' or '}'",
            Structure::PropertyList(_) => "']'",
            Structure::List(_) => "')'",
            Structure::Triple(Triple::Term) => "')>>'",
            Structure::Triple(Triple::Reified) => "'~' or '>>'",
            Structure::Annotation => "'|}'",
        }
    }
}

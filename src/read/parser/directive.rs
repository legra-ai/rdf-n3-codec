//! Prefixes, the base, quantifiers and keyword lists.

use super::{
    Emit, Parser,
    core::Step,
    emit::After,
    state::{Directive, State},
};
use crate::{
    ReadError,
    read::{keywords::Keyword, lexeme::Kind, terms::Shape},
    term::VariableKind,
};

impl Parser {
    /// `@` and a keyword at the start of a statement; `None` if it starts none.
    pub(super) fn begin_directive(&mut self, keyword: Keyword) -> Result<Option<Step>, ReadError> {
        let directive = match keyword {
            Keyword::Prefix => Directive::Label { dot: true },
            Keyword::Base => Directive::Base { dot: true },
            Keyword::Version => {
                self.extended("@version")?;
                Directive::Version { dot: true }
            }
            Keyword::ForAll => {
                self.extended("@forAll")?;
                Directive::Quantified(VariableKind::Universal)
            }
            Keyword::ForSome => {
                self.extended("@forSome")?;
                Directive::Quantified(VariableKind::Existential)
            }
            Keyword::Keywords => {
                self.extended("@keywords")?;
                self.keywords.begin();
                Directive::Keyword { first: true }
            }
            _ => return Ok(None),
        };
        self.state = State::Directive(directive);
        Ok(Some(Step::NEXT))
    }

    /// `PREFIX`, `BASE` or `VERSION`, which no period follows.
    pub(super) fn begin_sparql_directive(
        &mut self,
        keyword: Keyword,
    ) -> Result<Option<Step>, ReadError> {
        let directive = match keyword {
            Keyword::Prefix => Directive::Label { dot: false },
            Keyword::Base => Directive::Base { dot: false },
            Keyword::Version => {
                self.extended("VERSION")?;
                Directive::Version { dot: false }
            }
            _ => return Ok(None),
        };
        self.state = State::Directive(directive);
        Ok(Some(Step::NEXT))
    }

    #[inline(always)]
    pub(super) fn directive(
        &mut self,
        directive: Directive,
        kind: Kind,
        bytes: &[u8],
    ) -> Result<Step, ReadError> {
        self.state = match (directive, kind) {
            (Directive::Label { dot }, Kind::Name { colon }) if colon + 1 == bytes.len() => {
                Self::text(&bytes[..colon])?.clone_into(&mut self.label);
                State::Directive(Directive::Namespace { dot })
            }
            (Directive::Label { .. }, _) => {
                return Err(ReadError::Syntax("a prefix and its colon"));
            }
            (Directive::Namespace { dot }, Kind::Iri) => {
                self.names.declare(&self.label, Self::reference(bytes)?)?;
                Self::after_sparql_or(dot)
            }
            (Directive::Base { dot }, Kind::Iri) => {
                self.names.rebase(Self::reference(bytes)?)?;
                Self::after_sparql_or(dot)
            }
            (Directive::Namespace { .. } | Directive::Base { .. }, _) => {
                return Err(ReadError::Syntax("an IRI in angle brackets"));
            }
            (Directive::Version { dot }, Kind::ShortString) => {
                // Every version is read alike, but it must be a valid string.
                let place = self.terms.len();
                self.push_string(kind, bytes)?;
                self.terms.truncate(place);
                Self::after_sparql_or(dot)
            }
            (Directive::Version { .. }, _) => {
                return Err(ReadError::Syntax("a version between single quotes"));
            }
            (Directive::Quantified(variable), _) => return self.quantify(variable, kind, bytes),
            (Directive::AfterQuantified(variable), Kind::Comma) => {
                State::Directive(Directive::Quantified(variable))
            }
            (Directive::Keyword { .. }, Kind::Word) => {
                self.keywords.add(Self::text(bytes)?)?;
                State::Directive(Directive::AfterKeyword)
            }
            (Directive::AfterKeyword, Kind::Comma) => {
                State::Directive(Directive::Keyword { first: false })
            }
            (
                Directive::Dot
                | Directive::AfterQuantified(_)
                | Directive::AfterKeyword
                | Directive::Keyword { first: true },
                Kind::Dot,
            ) => State::Statement,
            (Directive::Keyword { .. }, _) => return Err(ReadError::Syntax("a keyword")),
            (Directive::Dot, _) => return Err(ReadError::Syntax("'.' after the directive")),
            _ => return Err(ReadError::Syntax("',' or '.'")),
        };
        Ok(Step::NEXT)
    }

    /// The text between the angle brackets.
    pub(super) fn reference(bytes: &[u8]) -> Result<&str, ReadError> {
        Self::text(&bytes[1..bytes.len() - 1])
    }

    const fn after_sparql_or(dot: bool) -> State {
        if dot {
            State::Directive(Directive::Dot)
        } else {
            State::Statement
        }
    }

    fn quantify(
        &mut self,
        kind: VariableKind,
        token: Kind,
        bytes: &[u8],
    ) -> Result<Step, ReadError> {
        let place = self.terms.len();
        let iri = self.iri(token, bytes)?;
        self.quantifiers.declare(iri.as_str(), kind, self.formula)?;
        self.terms
            .push_iri(iri, Shape::Quantified(kind, self.formula))?;
        self.after = After::Truncate(place);
        self.state = State::Directive(Directive::AfterQuantified(kind));
        Ok(Step {
            consumed: true,
            emit: Some(Emit::Quantifier(place)),
        })
    }
}

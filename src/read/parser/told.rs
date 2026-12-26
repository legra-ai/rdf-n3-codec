//! What is told of a token that the parser took.

use super::{
    Parser, Trail,
    frame::{Structure, Subject},
    state::{Directive, State},
    token::{Before, Seen},
};
use crate::{
    ReadError,
    read::{
        keywords::{self, Word},
        lexeme::Kind,
    },
    token::{Bracket, Keyword, Namespace, NumberKind, TokenKind},
    vocabulary::Vocabulary,
};

/// A [`TokenKind`] without its text.
#[derive(Clone, Copy, Debug)]
pub(super) enum Class {
    /// What the scanner says.
    Scanned,
    BareName,
    PrefixLabel,
    ListedWord,
    Boolean,
    Keyword(Keyword),
    Open(Bracket),
    Close(Bracket),
    Comment {
        is_detached: bool,
    },
}

impl Parser {
    pub(super) fn class(&self, kind: Kind, before: Before, word: Word, subject: Subject) -> Class {
        match (kind, before.state) {
            (Kind::Word, State::Directive(Directive::Keyword { .. })) => Class::ListedWord,
            (Kind::Name { .. }, State::Directive(Directive::Label { .. })) => Class::PrefixLabel,
            (Kind::Word | Kind::AtWord, _) => match word {
                Word::Keyword(keyword) => self.keyword(keyword),
                Word::Name | Word::Unknown => Class::BareName,
            },
            (Kind::Equals, _) => Class::Keyword(Keyword::SameAs),
            (Kind::Implies, _) => Class::Keyword(Keyword::Implies),
            (Kind::ImpliedBy, _) => Class::Keyword(Keyword::ImpliedBy),
            (Kind::Inverse, _) => Class::Keyword(Keyword::Inverse),
            (Kind::OpenFormula, _) => Class::Open(Bracket::Formula),
            (Kind::OpenList, _) => Class::Open(Bracket::List),
            (Kind::OpenBracket, _) => Class::Open(subject.bracket()),
            (Kind::CloseFormula, _) => Class::Close(Bracket::Formula),
            (Kind::CloseList, _) => Class::Close(Bracket::List),
            (Kind::CloseBracket, _) => Class::Close(match before.frame.structure {
                Structure::PropertyList(subject) => subject.bracket(),
                _ => Bracket::BlankNodePropertyList,
            }),
            _ => Class::Scanned,
        }
    }

    /// The class of a keyword that the parser has just taken.
    const fn keyword(&self, keyword: keywords::Keyword) -> Class {
        let dot = !matches!(
            self.state,
            State::Directive(Directive::Label { dot: false } | Directive::Base { dot: false })
        );
        Class::Keyword(match keyword {
            keywords::Keyword::True | keywords::Keyword::False => return Class::Boolean,
            keywords::Keyword::A => Keyword::A,
            keywords::Keyword::Is => Keyword::Is,
            keywords::Keyword::Of => Keyword::Of,
            keywords::Keyword::Has => Keyword::Has,
            keywords::Keyword::Id => Keyword::Id,
            keywords::Keyword::Prefix if dot => Keyword::Prefix,
            keywords::Keyword::Prefix => Keyword::SparqlPrefix,
            keywords::Keyword::Base if dot => Keyword::Base,
            keywords::Keyword::Base => Keyword::SparqlBase,
            keywords::Keyword::Keywords => Keyword::Keywords,
            keywords::Keyword::ForAll => Keyword::ForAll,
            keywords::Keyword::ForSome => Keyword::ForSome,
        })
    }

    /// The kind of `seen`, whose text is `text`, and the namespace of its
    /// prefix, if it has one.
    pub(in crate::read) fn told<'a>(
        &'a self,
        seen: Seen,
        text: &'a str,
        trail: &'a Trail,
    ) -> Result<(TokenKind<'a>, Option<Namespace<'a>>), ReadError> {
        let kind = match (seen.class, seen.lexeme.kind) {
            (Class::BareName, _) => {
                let found = self.known("")?;
                let namespace = found.view();
                return Ok((TokenKind::BareName { namespace }, Some(found)));
            }
            (Class::Scanned, Kind::Name { colon }) => {
                let prefix = &text[..colon];
                let found = self.known(prefix)?;
                let name = TokenKind::PrefixedName {
                    prefix,
                    local: &text[colon + 1..],
                    namespace: found.view(),
                };
                return Ok((name, Some(found)));
            }
            (Class::PrefixLabel, _) => {
                let prefix = &text[..text.len() - 1];
                let declared = trail.declared.as_ref();
                let namespace = declared.and_then(|reference| self.names.here(reference));
                return Ok((TokenKind::PrefixLabel { prefix }, namespace));
            }
            (Class::ListedWord, _) => TokenKind::ListedWord,
            (Class::Boolean, _) => TokenKind::Boolean,
            (Class::Keyword(keyword), _) => TokenKind::Keyword(keyword),
            (Class::Open(bracket), _) => TokenKind::Open(bracket),
            (Class::Close(bracket), _) => TokenKind::Close(bracket),
            (Class::Comment { is_detached }, _) => TokenKind::Comment {
                text: &text[1..],
                is_detached,
            },
            (Class::Scanned, kind) => Self::scanned(kind, text)?,
        };
        Ok((kind, None))
    }

    /// The namespace of a prefix that the parser has already looked up.
    fn known(&self, prefix: &str) -> Result<Namespace<'_>, ReadError> {
        self.names
            .namespace_of(prefix)
            .ok_or(ReadError::Syntax("a declared prefix"))
    }

    /// A kind that needs nothing but the scanner.
    fn scanned(kind: Kind, text: &str) -> Result<TokenKind<'_>, ReadError> {
        Ok(match kind {
            Kind::Iri => TokenKind::Iri,
            Kind::Blank => TokenKind::BlankNode { label: &text[2..] },
            Kind::QuickVariable => TokenKind::Variable { name: &text[1..] },
            Kind::ShortString | Kind::LongString => TokenKind::String,
            Kind::Language => TokenKind::LanguageTag { tag: &text[1..] },
            Kind::Datatype => TokenKind::DatatypeMark,
            Kind::Number(Vocabulary::Integer) => TokenKind::Number(NumberKind::Integer),
            Kind::Number(Vocabulary::Decimal) => TokenKind::Number(NumberKind::Decimal),
            Kind::Number(_) => TokenKind::Number(NumberKind::Double),
            Kind::Dot => TokenKind::Dot,
            Kind::Semicolon => TokenKind::Semicolon,
            Kind::Comma => TokenKind::Comma,
            Kind::Forward => TokenKind::Forward,
            Kind::Backward => TokenKind::Backward,
            // The parser takes none of these without a class of its own.
            _ => return Err(ReadError::Syntax("an N3 token")),
        })
    }
}

impl Subject {
    const fn bracket(self) -> Bracket {
        match self {
            Self::Blank => Bracket::BlankNodePropertyList,
            Self::Iri => Bracket::IriPropertyList,
        }
    }
}

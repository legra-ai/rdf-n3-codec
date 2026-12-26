//! Tokens, for a caller that wants them and not the items.
//!
//! The states that [`Parser::step`] goes through say all that is told of a
//! token, so the grammar has no part of its own for them.

use super::{
    Parser, Progress,
    emit::After,
    frame::{Frame, Role, Structure, Subject},
    state::{Directive, State},
};
use crate::{
    ReadError,
    read::{
        keywords::{self, Word},
        lexeme::{Kind, Lexeme},
        lines::LineBreaks,
        window::{Following, Window},
    },
    term::IriView,
    token::{
        Bracket, Keyword, LineGap, NumberKind, PathPart, StatementPart, TokenFacts, TokenKind,
        TokenRole,
    },
    vocabulary::Vocabulary,
};

/// A token that the grammar accepted, still at the front of the window.
#[derive(Clone, Copy, Debug)]
pub(in crate::read) struct Seen {
    pub(in crate::read) lexeme: Lexeme,
    pub(in crate::read) facts: TokenFacts,
    class: Class,
}

/// A [`TokenKind`] without its text.
#[derive(Clone, Copy, Debug)]
enum Class {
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

/// What is kept from one token to the next.
#[derive(Debug, Default)]
pub(in crate::read) struct Trail {
    /// The token lent last, which is still in the window.
    lent: Option<Lexeme>,
    /// Whether the token at the front starts a statement.
    starts: bool,
    /// Whether a token was lent.
    begun: bool,
}

/// The parser before it took a token.
#[derive(Clone, Copy)]
struct Before {
    state: State,
    frame: Frame,
    depth: usize,
}

impl Parser {
    /// Goes on to the next token.
    pub(in crate::read) fn run_tokens(
        &mut self,
        trail: &mut Trail,
        window: &mut Window,
    ) -> Result<Progress<Seen>, ReadError> {
        if let Some(lent) = trail.lent.take() {
            window.consume_written(lent);
        }
        loop {
            if self.state == State::ItemComplete {
                self.complete_item()?;
                self.drop_item();
                continue;
            }
            let mode = self.state.mode(self.frame.role == Role::Object);
            let Some(token) = window.peek_written(mode)? else {
                return Ok(Progress::Input);
            };
            if token.kind == Kind::End && self.state == State::Statement {
                return self.end();
            }
            let seen = if token.kind == Kind::Comment {
                let Some(is_detached) = window.empty_line_follows(token)? else {
                    return Ok(Progress::Input);
                };
                self.comment(token, is_detached)
            } else {
                let subject = if token.kind == Kind::OpenBracket && self.state == State::Item {
                    let Some(subject) = self.subject_of_properties(token, window)? else {
                        return Ok(Progress::Input);
                    };
                    subject
                } else {
                    Subject::Blank
                };
                let word = self.word(token, window.bytes(token))?;
                let before = Before {
                    state: self.state,
                    frame: self.frame,
                    depth: self.outer.len(),
                };
                let step = self.step(token, window.bytes(token))?;
                self.drop_item();
                if !step.consumed {
                    trail.starts |= before.state == State::Statement;
                    continue;
                }
                let starts = std::mem::take(&mut trail.starts);
                self.seen(token, before, starts, word, subject)
            };
            trail.lent = Some(token);
            let gap = Self::gap(window.lines(), !std::mem::replace(&mut trail.begun, true));
            return Ok(Progress::Item(Seen {
                facts: TokenFacts { gap, ..seen.facts },
                ..seen
            }));
        }
    }

    /// Nobody asks for the item, so what it needed can go.
    fn drop_item(&mut self) {
        std::mem::replace(&mut self.after, After::Keep).apply(&mut self.terms);
    }

    const fn gap(lines: LineBreaks, first: bool) -> LineGap {
        if lines.empty_line() {
            LineGap::EmptyLine
        } else if first || lines.any() {
            LineGap::NextLine
        } else {
            LineGap::SameLine
        }
    }

    /// Whether `id` follows the `[` at the front.
    fn subject_of_properties(
        &self,
        bracket: Lexeme,
        window: &mut Window,
    ) -> Result<Option<Subject>, ReadError> {
        if self.keywords.meaning("id") != Word::Keyword(keywords::Keyword::Id) {
            return Ok(Some(Subject::Blank));
        }
        Ok(window.following(bracket)?.map(|next| match next {
            Following::Id => Subject::Iri,
            Following::Other => Subject::Blank,
        }))
    }

    /// What a word means before the parser takes it. That may change the list
    /// of keywords.
    fn word(&self, token: Lexeme, bytes: &[u8]) -> Result<Word, ReadError> {
        match token.kind {
            Kind::Word => Ok(self.keywords.meaning(Self::text(bytes)?)),
            Kind::AtWord => Ok(keywords::Keyword::parse(Self::text(&bytes[1..])?)
                .map_or(Word::Unknown, Word::Keyword)),
            _ => Ok(Word::Unknown),
        }
    }

    const fn comment(&self, lexeme: Lexeme, is_detached: bool) -> Seen {
        Seen {
            lexeme,
            class: Class::Comment { is_detached },
            facts: TokenFacts {
                role: TokenRole::Separator,
                statement: match self.state {
                    State::Statement => StatementPart::Between,
                    _ => StatementPart::Within,
                },
                path: PathPart::Outside,
                depth: self.outer.len(),
                gap: LineGap::SameLine,
            },
        }
    }

    /// What is known of `lexeme`, which the parser has just taken.
    fn seen(
        &self,
        lexeme: Lexeme,
        before: Before,
        starts: bool,
        word: Word,
        subject: Subject,
    ) -> Seen {
        let closes = matches!(
            lexeme.kind,
            Kind::CloseFormula | Kind::CloseList | Kind::CloseBracket
        );
        // A closing bracket belongs where its opening one does.
        let frame = if closes { self.frame } else { before.frame };
        let declares = matches!(before.state, State::Directive(_))
            || matches!(self.state, State::Directive(_));
        Seen {
            lexeme,
            class: self.class(lexeme.kind, before, word, subject),
            facts: TokenFacts {
                role: if closes {
                    frame.role.told()
                } else if declares {
                    TokenRole::Declaration
                } else {
                    Self::role(lexeme.kind, before)
                },
                statement: if starts || (before.state == State::Statement && !closes) {
                    StatementPart::First
                } else if self.state == State::Statement && lexeme.kind != Kind::OpenFormula {
                    StatementPart::Last
                } else {
                    StatementPart::Within
                },
                path: match lexeme.kind {
                    Kind::Forward | Kind::Backward => PathPart::Operator,
                    _ if frame.path.is_some() => PathPart::Step,
                    _ => PathPart::Outside,
                },
                depth: self.outer.len().min(before.depth),
                gap: LineGap::SameLine,
            },
        }
    }

    const fn role(kind: Kind, before: Before) -> TokenRole {
        match (before.state, kind) {
            (_, Kind::Dot | Kind::Semicolon | Kind::Comma) => TokenRole::Separator,
            (State::Verb(_) | State::Of, _) => TokenRole::Verb,
            (State::Bracket | State::BracketName, _) => TokenRole::Subject,
            _ => before.frame.role.told(),
        }
    }

    fn class(&self, kind: Kind, before: Before, word: Word, subject: Subject) -> Class {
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

    /// The kind of `seen`, whose text is `text`.
    pub(in crate::read) fn kind<'a>(
        &'a self,
        seen: Seen,
        text: &'a str,
    ) -> Result<TokenKind<'a>, ReadError> {
        Ok(match (seen.class, seen.lexeme.kind) {
            (Class::BareName, _) => TokenKind::BareName {
                namespace: self.names.view("")?,
            },
            (Class::PrefixLabel, _) => TokenKind::PrefixLabel {
                prefix: &text[..text.len() - 1],
            },
            (Class::ListedWord, _) => TokenKind::ListedWord,
            (Class::Boolean, _) => TokenKind::Boolean,
            (Class::Keyword(keyword), _) => TokenKind::Keyword(keyword),
            (Class::Open(bracket), _) => TokenKind::Open(bracket),
            (Class::Close(bracket), _) => TokenKind::Close(bracket),
            (Class::Comment { is_detached }, _) => TokenKind::Comment {
                text: &text[1..],
                is_detached,
            },
            (Class::Scanned, Kind::Name { colon }) => TokenKind::PrefixedName {
                prefix: &text[..colon],
                local: &text[colon + 1..],
                namespace: self.names.view(&text[..colon])?,
            },
            (Class::Scanned, kind) => Self::scanned(kind, text)?,
        })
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

impl Role {
    const fn told(self) -> TokenRole {
        match self {
            Self::Subject => TokenRole::Subject,
            Self::Predicate | Self::PredicateOf => TokenRole::Verb,
            Self::Object => TokenRole::Object,
            Self::Member => TokenRole::Member,
        }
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

impl crate::read::names::Names {
    /// The namespace of a prefix that the parser has already looked up.
    fn view(&self, prefix: &str) -> Result<IriView<'_>, ReadError> {
        self.namespace(prefix)
            .map(|namespace| IriView::new_unchecked(namespace.as_str()))
            .ok_or(ReadError::Syntax("a declared prefix"))
    }
}

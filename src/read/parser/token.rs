//! Tokens, for a caller that wants them and not the items.
//!
//! The states that [`Parser::step`] goes through say all that is told of a
//! token, so the grammar has no part of its own for them.

use iri_rfc3987::IriRef;

use super::{
    Parser, Progress,
    emit::After,
    frame::{Frame, Role, Subject},
    state::{Directive, State},
    told::Class,
};
use crate::{
    ReadError,
    read::{
        keywords::{self, Word},
        lexeme::{Kind, Lexeme},
        lines::LineBreaks,
        window::{Following, Window},
    },
    token::{LineGap, PathPart, StatementPart, TokenFacts, TokenRole},
};

/// A token that the grammar accepted, still at the front of the window.
#[derive(Clone, Copy, Debug)]
pub(in crate::read) struct Seen {
    pub(in crate::read) lexeme: Lexeme,
    pub(in crate::read) facts: TokenFacts,
    pub(super) class: Class,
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
    /// What the prefix whose label was lent last is declared for, if a valid
    /// IRI follows.
    pub(in crate::read) declared: Option<IriRef<String>>,
}

/// The parser before it took a token.
#[derive(Clone, Copy)]
pub(super) struct Before {
    pub(super) state: State,
    pub(super) frame: Frame,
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
                let subject = match (token.kind, self.state) {
                    (Kind::OpenBracket, State::Item) => {
                        let Some(subject) = self.subject_of_properties(token, window)? else {
                            return Ok(Progress::Input);
                        };
                        subject
                    }
                    (Kind::Name { .. }, State::Directive(Directive::Label { .. })) => {
                        let Some(iri) = window.following_iri(token)? else {
                            return Ok(Progress::Input);
                        };
                        trail.declared = iri.and_then(|iri| self.declared(iri).ok());
                        Subject::Blank
                    }
                    _ => Subject::Blank,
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

    /// What the prefix that is being declared gets for the reference `iri`.
    fn declared(&self, iri: &[u8]) -> Result<IriRef<String>, ReadError> {
        self.names.declared(Self::reference(iri)?)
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
            Kind::CloseFormula
                | Kind::CloseList
                | Kind::CloseBracket
                | Kind::CloseTriple
                | Kind::CloseReified
                | Kind::CloseAnnotation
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
            (_, Kind::Tilde) => TokenRole::Reifier,
            (State::Verb(_) | State::Of, _) => TokenRole::Verb,
            (State::Bracket | State::BracketName, _) => TokenRole::Subject,
            _ => before.frame.role.told(),
        }
    }
}

impl Role {
    const fn told(self) -> TokenRole {
        match self {
            Self::Subject => TokenRole::Subject,
            Self::Predicate | Self::PredicateOf => TokenRole::Verb,
            Self::Object => TokenRole::Object,
            Self::Member => TokenRole::Member,
            Self::Reifier => TokenRole::Reifier,
        }
    }
}

//! What may come next.

use crate::{read::lexeme::Mode, term::VariableKind};

/// What a verb follows, which decides what may stand in its place.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum VerbAfter {
    /// The subject of a statement, which may stand alone.
    Subject,
    /// `[`, where `]` makes a blank node without statements.
    Bracket,
    /// `[ id :x`, which needs a verb.
    Named,
    /// `;`, which may be repeated and may end the list.
    Semicolon,
}

/// A directive in progress, or what must follow one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Directive {
    /// The label of `@prefix` or `PREFIX`; `dot` for the former.
    Label { dot: bool },
    /// The namespace, after the label.
    Namespace { dot: bool },
    /// The IRI of `@base` or `BASE`.
    Base { dot: bool },
    /// The string after `@version` or `VERSION`.
    Version { dot: bool },
    /// The period of `@prefix`, `@base` and `@version`.
    Dot,
    /// A name after `@forAll` or `@forSome`.
    Quantified(VariableKind),
    /// `,` or `.` after such a name.
    AfterQuantified(VariableKind),
    /// A word after `@keywords`, or `.`.
    Keyword { first: bool },
    /// `,` or `.` after such a word.
    AfterKeyword,
}

/// What may come next where a triple gets a name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Naming {
    /// The end of a triple in a term's place, or `~` in a reified one.
    AfterTriple,
    /// The name after `~`, or what follows if it has none.
    Reifier,
    /// `{|` after the reifier of a statement, or whatever may follow the
    /// statement; `>>` in a reified triple.
    AfterReifier,
}

/// What may come next.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum State {
    /// A statement, a directive, or the end of the formula.
    Statement,
    Directive(Directive),
    /// A path item: the start of an expression, or what follows `!` or `^`.
    Item,
    /// `^^` or a language tag. The string is on top of the stack.
    AfterString,
    /// The datatype of the string on top of the stack.
    Datatype,
    /// Nothing yet: the item on top of the stack is complete.
    ItemComplete,
    /// `!`, `^`, or whatever ends the expression on top of the stack.
    AfterItem,
    /// What tells `[ id :x` from `[`.
    Bracket,
    /// The IRI after `[ id`.
    BracketName,
    Verb(VerbAfter),
    /// `of`, after `is` and a predicate.
    Of,
    /// `,`, `;`, or the end of the statement or property list.
    AfterObject,
    /// A list's member, or its end.
    Member,
    Naming(Naming),
}

impl State {
    /// How the scanner must read the next token. `object` says that the
    /// expression in progress is an object, outside of a list.
    pub(super) const fn mode(self, object: bool) -> Mode {
        Mode {
            separator: match self {
                Self::AfterString | Self::AfterItem => object,
                Self::AfterObject
                | Self::Naming(_)
                | Self::Directive(
                    Directive::Dot | Directive::AfterQuantified(_) | Directive::AfterKeyword,
                ) => true,
                _ => false,
            },
            tagged: matches!(self, Self::AfterString),
        }
    }
}

//! Tokens.

use crate::vocabulary::Vocabulary;

/// What a token is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Kind {
    /// `<…>`.
    Iri,
    /// `prefix:local`, with the position of the first colon.
    Name {
        colon: usize,
    },
    /// A word without a colon, such as `a`.
    Word,
    /// `@` and a word, where no string precedes.
    AtWord,
    /// `@` and a language tag, right after a string.
    Language,
    /// The same with a base direction, whose `--` is at this place.
    DirectedLanguage {
        dashes: usize,
    },
    /// `_:label`.
    Blank,
    /// `?name`.
    QuickVariable,
    /// A string between single quotes of either kind.
    ShortString,
    /// A string between tripled quotes of either kind.
    LongString,
    /// A number and its datatype.
    Number(Vocabulary),
    Dot,
    Semicolon,
    Comma,
    OpenFormula,
    CloseFormula,
    OpenBracket,
    CloseBracket,
    OpenList,
    CloseList,
    /// `<<(`.
    OpenTriple,
    /// `)>>`.
    CloseTriple,
    /// `<<`.
    OpenReified,
    /// `>>`.
    CloseReified,
    /// `{|`.
    OpenAnnotation,
    /// `|}`.
    CloseAnnotation,
    /// `~`.
    Tilde,
    /// `!`.
    Forward,
    /// `^`.
    Backward,
    /// `^^`.
    Datatype,
    /// `=`.
    Equals,
    /// `=>`.
    Implies,
    /// `<=`.
    ImpliedBy,
    /// `<-`.
    Inverse,
    /// `#` and the rest of its line, only if the caller takes tokens.
    Comment,
    /// The end of the input.
    End,
}

/// A token at the front of the window.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Lexeme {
    pub(super) kind: Kind,
    /// Its length in bytes, delimiters included.
    pub(super) length: usize,
}

/// What the state of the parser says about the next token.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Mode {
    /// A period can only end a statement here, so a digit after it need not
    /// be awaited.
    pub(super) separator: bool,
    /// A string came just before, so `@` starts its language tag.
    pub(super) tagged: bool,
}

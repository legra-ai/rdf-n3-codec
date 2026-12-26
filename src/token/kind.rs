//! What a token is.

/// What a token is, with its parts as the document writes them: escapes are
/// not decoded.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum TokenKind<'a> {
    /// `<…>`.
    Iri,
    /// `prefix:local`. [`Token::namespace`](super::Token::namespace) is what the
    /// prefix stands for here.
    PrefixedName {
        /// The part before the colon.
        prefix: &'a str,
        /// The part after it.
        local: &'a str,
    },
    /// A name without a colon, in the namespace of the empty prefix. Only
    /// documents with `@keywords` have these.
    BareName,
    /// The prefix that a declaration defines, with its colon.
    /// [`Token::namespace`](super::Token::namespace) is what it gets.
    PrefixLabel {
        /// The part before the colon.
        prefix: &'a str,
    },
    /// A word in the list after `@keywords`.
    ListedWord,
    /// `_:label`.
    BlankNode {
        /// The part after `_:`.
        label: &'a str,
    },
    /// `?name`.
    Variable {
        /// The part after `?`.
        name: &'a str,
    },
    /// A string with its quotes. Its language tag, or `^^` and its datatype,
    /// are the tokens after it.
    String,
    /// `@` and a language tag.
    LanguageTag {
        /// The part after `@`, with the base direction if there is one:
        /// `en--ltr`.
        tag: &'a str,
    },
    /// `^^`.
    DatatypeMark,
    /// A number without quotes.
    Number(NumberKind),
    /// `true` or `false`, or either with `@`.
    Boolean,
    /// A word or symbol with a meaning of its own.
    Keyword(Keyword),
    /// `.`.
    Dot,
    /// `;`.
    Semicolon,
    /// `,`.
    Comma,
    /// `{`, `(`, `[`, `<<(`, `<<` or `{|`.
    Open(Bracket),
    /// `}`, `)`, `]`, `)>>`, `>>` or `|}`.
    Close(Bracket),
    /// `!`, a path to the object.
    Forward,
    /// `^`, a path to the subject.
    Backward,
    /// `~`, before the name of a triple.
    Tilde,
    /// `#` and the rest of its line, without the line break.
    Comment {
        /// The part after `#`, white space included.
        text: &'a str,
        /// Whether an empty line follows. It may hold white space.
        is_detached: bool,
    },
}

/// The datatype that a number has by its form.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NumberKind {
    /// `1`.
    Integer,
    /// `1.5`.
    Decimal,
    /// `1e5`.
    Double,
}

/// A word or symbol with a meaning of its own. Older N3 writes the words also
/// with `@`, which the token's text shows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Keyword {
    /// `a`.
    A,
    /// `=`.
    SameAs,
    /// `=>`.
    Implies,
    /// `<=`.
    ImpliedBy,
    /// `<-`.
    Inverse,
    /// `is`, before a verb and `of`.
    Is,
    /// `of`.
    Of,
    /// `has`.
    Has,
    /// `id`, after `[`.
    Id,
    /// `@prefix`, whose declaration ends with a period.
    Prefix,
    /// `@base`, likewise.
    Base,
    /// `PREFIX`, whose declaration has no period.
    SparqlPrefix,
    /// `BASE`, likewise.
    SparqlBase,
    /// `@version`, whose declaration ends with a period.
    Version,
    /// `VERSION`, whose declaration has no period.
    SparqlVersion,
    /// `@forAll`.
    ForAll,
    /// `@forSome`.
    ForSome,
    /// `@keywords`.
    Keywords,
}

/// What a pair of brackets holds. Both brackets of a pair say the same.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Bracket {
    /// `{ … }`.
    Formula,
    /// `( … )`.
    List,
    /// `[ … ]`, which stands for a blank node.
    BlankNodePropertyList,
    /// `[ id :x … ]`, which stands for the IRI after `id`.
    IriPropertyList,
    /// `<<( … )>>`.
    TripleTerm,
    /// `<< … >>`, which stands for the name of the triple.
    ReifiedTriple,
    /// `{| … |}`, statements about the name of the statement before it.
    Annotation,
}

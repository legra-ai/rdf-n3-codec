//! What a token is.

use crate::term::IriView;

/// What a token is, with its parts as the document writes them: escapes are
/// not decoded.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum TokenKind<'a> {
    /// `<…>`.
    Iri,
    /// `prefix:local`.
    PrefixedName {
        /// The part before the colon.
        prefix: &'a str,
        /// The part after it.
        local: &'a str,
        /// What the prefix stands for here. A later declaration may change it.
        /// With [`RelativeIris::Kept`](crate::RelativeIris::Kept) it can be a
        /// relative reference, not an IRI:
        /// [`Token::namespace`](super::Token::namespace) says which it is.
        namespace: IriView<'a>,
    },
    /// A name without a colon, in the namespace of the empty prefix. Only
    /// documents with `@keywords` have these.
    BareName {
        /// What the empty prefix stands for here, as for a prefixed name.
        namespace: IriView<'a>,
    },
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
        /// The part after `@`.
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
    /// `{`, `(` or `[`.
    Open(Bracket),
    /// `}`, `)` or `]`.
    Close(Bracket),
    /// `!`, a path to the object.
    Forward,
    /// `^`, a path to the subject.
    Backward,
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
}

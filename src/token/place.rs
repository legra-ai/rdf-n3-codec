//! What the grammar knows of a token's place.

/// The part of its statement that a token belongs to. Inside brackets that is
/// the statement or list directly in them; a bracket itself belongs to what is
/// around the pair.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TokenRole {
    /// The term that a statement starts with, or the `id` of a property list
    /// and the IRI after it. With `is … of`, `<-` or `<=` this is still the
    /// term on the left.
    Subject,
    /// The verb, with `is`, `of`, `has` and `<-`.
    Verb,
    /// The term after the verb, or after `,`.
    Object,
    /// A member of a list.
    Member,
    /// The name of a triple and the `~` before it, and an annotation
    /// `{| … |}`.
    Reifier,
    /// A part of `@prefix`, `@base`, `@version`, `PREFIX`, `BASE`, `VERSION`,
    /// `@forAll`, `@forSome` or `@keywords`, with its `,` and `.`.
    Declaration,
    /// None: a comment, or `.`, `;` or `,` between the parts of statements.
    Separator,
}

/// Where in its statement or declaration a token stands. What
/// [`TokenRole`] says of brackets holds here too: in a formula each statement
/// has its own first and last token.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StatementPart {
    /// It starts one.
    First,
    /// It neither starts nor ends one. The last statement of a formula may
    /// have no last token, as the `}` belongs to the statement around it.
    Within,
    /// It ends one: a period, or what follows `PREFIX`, `BASE` or `VERSION`.
    Last,
    /// It is a comment that stands in no statement of the innermost formula.
    Between,
}

/// Whether a token belongs to a path, such as `:a!:b^:c`.
///
/// The first term of a path is [`Self::Outside`]: only the operator after it
/// makes it a path, and the term may be a formula of any size. It is the term
/// that ended just before the [`Self::Operator`]. No white space belongs
/// around an operator, though N3 allows it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PathPart {
    /// No operator comes before it in its expression.
    Outside,
    /// `!` or `^`.
    Operator,
    /// It is a part of the term after an operator. Of a term in brackets these
    /// are the brackets.
    Step,
}

/// What comes between a token and the one before it, comments being tokens
/// too.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum LineGap {
    /// No line break.
    SameLine,
    /// One line break. The first token of a document has this at least.
    NextLine,
    /// At least one empty line, which may hold white space.
    EmptyLine,
}

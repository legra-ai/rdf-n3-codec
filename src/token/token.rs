//! Tokens.

use iri_rfc3987::IriRef;
use rdf_structural_model::DocumentPosition;

use super::{LineGap, Namespace, PathPart, StatementPart, TokenEnd, TokenKind, TokenRole};
use crate::read::Names;

/// A token of a document. It borrows from the reader until the next pull.
#[derive(Clone, Copy, Debug)]
pub struct Token<'a> {
    pub(crate) text: &'a str,
    pub(crate) position: DocumentPosition,
    pub(crate) kind: TokenKind<'a>,
    /// The prefixes in force.
    pub(crate) names: &'a Names,
    /// What a prefix is declared for, if this is its label and a valid IRI
    /// follows.
    pub(crate) declared: Option<&'a IriRef<String>>,
    pub(crate) facts: TokenFacts,
}

/// What does not depend on the text.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TokenFacts {
    pub(crate) role: TokenRole,
    pub(crate) statement: StatementPart,
    pub(crate) path: PathPart,
    pub(crate) depth: usize,
    pub(crate) gap: LineGap,
}

impl<'a> Token<'a> {
    /// The text, exactly as the document has it.
    #[must_use]
    pub const fn text(&self) -> &'a str {
        self.text
    }

    /// Where it starts.
    #[must_use]
    pub const fn position(&self) -> DocumentPosition {
        self.position
    }

    /// What it is.
    #[must_use]
    pub const fn kind(&self) -> TokenKind<'a> {
        self.kind
    }

    /// What its prefix stands for: that of a prefixed name, the empty one of a
    /// name without a colon, and the one that a declaration defines.
    ///
    /// The label in a declaration has the namespace that it gets there. So a
    /// program that gives prefixes other labels can write the new one at once.
    /// It has none if no valid IRI follows it, which the next pull reports.
    ///
    /// It is looked up only when asked for.
    #[must_use]
    pub fn namespace(&self) -> Option<Namespace<'a>> {
        match self.kind {
            TokenKind::PrefixedName { prefix, .. } => self.names.namespace_of(prefix),
            TokenKind::BareName => self.names.namespace_of(""),
            TokenKind::PrefixLabel { .. } => self.names.here(self.declared?),
            _ => None,
        }
    }

    /// The part of its statement that it belongs to.
    #[must_use]
    pub const fn role(&self) -> TokenRole {
        self.facts.role
    }

    /// Whether it starts or ends a statement.
    #[must_use]
    pub const fn statement(&self) -> StatementPart {
        self.facts.statement
    }

    /// Whether it belongs to a path.
    #[must_use]
    pub const fn path(&self) -> PathPart {
        self.facts.path
    }

    /// How many brackets are open around it. Both brackets of a pair have the
    /// depth of what is around them.
    #[must_use]
    pub const fn depth(&self) -> usize {
        self.facts.depth
    }

    /// The line breaks before it.
    #[must_use]
    pub const fn gap(&self) -> LineGap {
        self.facts.gap
    }

    /// What to keep of it to know whether the next token needs white space
    /// before it.
    #[must_use]
    pub fn end(&self) -> TokenEnd {
        TokenEnd::of(self.text)
    }
}

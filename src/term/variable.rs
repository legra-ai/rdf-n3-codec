//! Borrowed variables.

use super::FormulaId;

/// How a document introduces a variable.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum VariableKind {
    /// `?x`: universal, for the whole document.
    Quick,
    /// A name that `@forAll` declares.
    Universal,
    /// A name that `@forSome` declares.
    Existential,
}

/// A borrowed variable.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct VariableView<'a> {
    kind: VariableKind,
    name: &'a str,
    scope: FormulaId,
}

impl<'a> VariableView<'a> {
    /// A variable. `name` is `x` for `?x`, whose scope is the document, and
    /// otherwise the full IRI that a [`Quantifier`](crate::Quantifier) declares
    /// in `scope`.
    #[must_use]
    pub const fn new(kind: VariableKind, name: &'a str, scope: FormulaId) -> Self {
        Self { kind, name, scope }
    }

    /// How the document introduced the variable.
    #[must_use]
    pub const fn kind(self) -> VariableKind {
        self.kind
    }

    /// The name: `x` for `?x`, and the full IRI for a name that `@forAll` or
    /// `@forSome` declares.
    #[must_use]
    pub const fn name(self) -> &'a str {
        self.name
    }

    /// The formula over which the variable ranges: the one with the
    /// declaration, and the document for `?x`.
    #[must_use]
    pub const fn scope(self) -> FormulaId {
        self.scope
    }
}

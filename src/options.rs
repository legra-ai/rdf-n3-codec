//! What a caller chooses before reading.

use std::num::NonZeroUsize;

/// Bounds on what the reader retains of a document.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReadLimits {
    /// The longest token, and the longest resolved IRI.
    pub token_bytes: NonZeroUsize,
    /// The most prefixes a document may declare.
    pub prefixes: usize,
}

/// Bounds on what the writer retains.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WriteLimits {
    /// The most text that waits for its place: open formulas, and formulas and
    /// lists that no statement has used yet.
    pub held_bytes: NonZeroUsize,
    /// The most prefixes that may be declared.
    pub prefixes: usize,
}

/// Which syntax beside the current N3 grammar the reader accepts.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Dialect {
    /// The current grammar, and the older syntax it dropped: `@forAll`,
    /// `@forSome`, `@keywords`, and `@` before `a`, `is`, `of`, `has`,
    /// `true` and `false`. None of it is valid in the current grammar, so no
    /// current document changes its meaning.
    #[default]
    Extended,
    /// The current grammar only. The older syntax is
    /// [`ReadError::Unsupported`](crate::ReadError::Unsupported).
    Current,
}

/// What a relative IRI is where no base is in force.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RelativeIris {
    /// An error: [`ReadError::RelativeIri`](crate::ReadError::RelativeIri).
    #[default]
    Refused,
    /// Kept as it is written. The reader then accepts what it would accept
    /// with a base. The namespace of a prefix that depends on the base is
    /// [`Namespace::Relative`](crate::Namespace::Relative).
    Kept,
}

/// What `:a <= :b` states.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ImpliedBy {
    /// `:a log:impliedBy :b`, as the current specification says.
    #[default]
    ImpliedBy,
    /// `:b log:implies :a`, as cwm and RDFLib read it.
    ReversedImplies,
}

/// Everything the parser is configured with.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ReadOptions {
    pub(crate) limits: ReadLimits,
    pub(crate) dialect: Dialect,
    pub(crate) implied_by: ImpliedBy,
    pub(crate) implied_default_prefix: bool,
    pub(crate) nesting: usize,
    pub(crate) quantifiers: usize,
    /// Whether to keep track of where items are written.
    pub(crate) positions: bool,
}

impl ReadOptions {
    pub(crate) const NESTING: usize = 10_000;
    pub(crate) const QUANTIFIERS: usize = 10_000;
    /// The least bound on the text of held terms.
    const HELD_BYTES: usize = 4 << 20;
    /// The longest tokens of which any combination may be held.
    const HELD_TOKENS: usize = 32;

    pub(crate) fn new(limits: ReadLimits) -> Self {
        Self {
            limits,
            dialect: Dialect::default(),
            implied_by: ImpliedBy::default(),
            implied_default_prefix: true,
            nesting: Self::NESTING,
            quantifiers: Self::QUANTIFIERS,
            positions: false,
        }
    }

    pub(crate) fn token_bytes(&self) -> usize {
        self.limits.token_bytes.get()
    }

    /// The most text that the terms of open structures may take.
    pub(crate) fn held_bytes(&self) -> usize {
        self.token_bytes()
            .saturating_mul(Self::HELD_TOKENS)
            .max(Self::HELD_BYTES)
    }
}

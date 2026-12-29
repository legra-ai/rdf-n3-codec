#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]

mod error;
#[cfg(feature = "format")]
mod format;
mod generalized;
mod item;
mod options;
mod ordinal;
mod quantifiers;
mod read;
mod term;
mod token;
mod vocabulary;
mod write;

pub use error::ReadError;
#[cfg(feature = "format")]
pub use format::{N3Format, N3Triples};
pub use generalized::{N3Extension, N3Term, N3Triple};
pub use iri_namespace::ExpansionError;
pub use item::{Item, Quantifier, Statement, StatementForm, StatementOrigin};
pub use memory_budget::reader::{MemoryBudget, MemoryBudgetError};
pub use options::{Dialect, ImpliedBy, ReadLimits, RelativeIris, WriteLimits};
pub use ordinal::StatementOrdinal;
pub use rdf_structural_model::{BaseDirection, BlankNodeOrigin, DatatypeOrigin, DocumentPosition};
pub use read::{Comment, N3Reader, N3TokenReader};
pub use term::{
    BlankNodeView, FormulaId, IriView, LanguageView, LiteralView, Term, TripleView, VariableKind,
    VariableView,
};
pub use token::{
    Bracket, Keyword, LineGap, Namespace, NumberKind, PathPart, RelativeNamespace, Spacing,
    StatementPart, Token, TokenEnd, TokenKind, TokenRole,
};
pub use write::{N3Encoder, N3Writer, WriteError};

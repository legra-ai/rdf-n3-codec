#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]

mod error;
mod generalized;
mod item;
mod options;
mod quantifiers;
mod read;
mod term;
mod vocabulary;
mod write;

pub use error::ReadError;
pub use generalized::{N3Extension, N3Term, N3Triple};
pub use iri_namespace::ExpansionError;
pub use item::{Item, Quantifier, Statement, StatementForm, StatementOrigin};
pub use memory_budget::reader::{MemoryBudget, MemoryBudgetError};
pub use options::{Dialect, ImpliedBy, ReadLimits, WriteLimits};
pub use rdf_structural_model::{BlankNodeOrigin, DatatypeOrigin, DocumentPosition};
pub use read::{Comment, N3Reader};
pub use term::{
    BlankNodeView, FormulaId, IriView, LanguageView, LiteralView, Term, VariableKind, VariableView,
};
pub use write::{N3Encoder, N3Writer, WriteError};

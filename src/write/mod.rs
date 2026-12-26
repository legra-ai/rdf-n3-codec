//! The writer: each item becomes text, then goes to the sink.

mod clock;
mod error;
mod fragment;
mod level;
mod names;
mod part;
mod plain;
mod quoted;
mod rope;
mod spelling;
mod statement;
mod text_eq;
mod writer;

pub use error::WriteError;
pub use writer::N3Writer;

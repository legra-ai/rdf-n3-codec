//! The writer: each item becomes text, then goes to the sink.

mod error;
mod fragment;
mod level;
mod rope;
mod spelling;
mod statement;
mod writer;

pub use error::WriteError;
pub use writer::N3Writer;

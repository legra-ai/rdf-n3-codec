//! The encoder, which turns items into text, and the writer, which hands the
//! text to a sink.

mod clock;
mod encoder;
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

pub use encoder::N3Encoder;
pub use error::WriteError;
pub use writer::N3Writer;

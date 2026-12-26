//! The reader: an asynchronous shell around a parser that never waits.

mod escapes;
mod keywords;
mod lexeme;
mod names;
mod parser;
mod reader;
mod scan;
mod terms;
mod window;

pub use reader::N3Reader;
pub(crate) use scan::NumberToken;

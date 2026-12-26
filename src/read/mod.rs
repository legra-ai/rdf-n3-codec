//! The reader: an asynchronous shell around a parser that never waits.

mod comments;
mod escapes;
mod keywords;
mod lexeme;
mod lines;
mod names;
mod parser;
mod reader;
mod scan;
mod source;
mod terms;
mod token_reader;
mod triples;
mod unbased;
mod window;

pub use comments::Comment;
pub(crate) use names::Names;
pub use reader::N3Reader;
pub(crate) use scan::NumberToken;
pub use token_reader::N3TokenReader;
pub(crate) use triples::HeldTriple;

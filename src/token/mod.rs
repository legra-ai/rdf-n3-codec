//! Tokens as a document writes them.

mod kind;
mod namespace;
mod place;
mod spacing;
#[allow(clippy::module_inception)]
mod token;

pub use kind::{Bracket, Keyword, NumberKind, TokenKind};
pub use namespace::{Namespace, RelativeNamespace};
pub use place::{LineGap, PathPart, StatementPart, TokenRole};
pub use spacing::{Spacing, TokenEnd};
pub use token::Token;
pub(crate) use token::TokenFacts;

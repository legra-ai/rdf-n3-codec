//! The parser: takes one token at a time and may give an item for it.
//!
//! It is a push-down automaton. [`State`](state::State) says what may come
//! next, and one [`Frame`](frame::Frame) for each open formula, list and
//! property list says what to go back to.

mod annotation;
mod core;
mod directive;
mod emit;
mod formula;
mod frame;
mod item;
mod list;
mod literal;
mod objects;
mod places;
mod run;
mod state;
mod token;
mod told;
mod triple;
mod verb;

pub(super) use core::Parser;
pub(super) use emit::Emit;
pub(super) use run::Progress;
pub(super) use token::Trail;

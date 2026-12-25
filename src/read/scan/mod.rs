//! The scanner: finds the token at the front of the buffered bytes.

mod names;
mod numbers;
mod quoted;
mod scanner;
mod symbols;

pub(super) use scanner::{Scan, Scanner};

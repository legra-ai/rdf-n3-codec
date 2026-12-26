//! The part of the input that is in memory.

mod ahead;
mod space;
mod unfinished;
#[allow(clippy::module_inception)]
mod window;
mod written;

pub(super) use ahead::Following;
pub(super) use window::Window;

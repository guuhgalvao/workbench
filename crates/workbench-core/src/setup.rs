//! "Começar do zero" (phase 23): the stack with its dependencies, what is
//! already on the PC, and a plan run step by step with a journal to resume.

mod detect;
mod journal;
mod run;
mod stack;
mod system;

pub use detect::*;
pub use journal::*;
pub use run::*;
pub use stack::*;
pub use system::*;

#[cfg(test)]
mod tests;

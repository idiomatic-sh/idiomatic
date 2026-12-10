//! The go domain's `siblings` concept: where an element stands among the children of its parent, trivia left out.

pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;

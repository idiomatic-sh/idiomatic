//! The go domain's `siblings` concept: where an element stands among the children of its parent, trivia left out.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;

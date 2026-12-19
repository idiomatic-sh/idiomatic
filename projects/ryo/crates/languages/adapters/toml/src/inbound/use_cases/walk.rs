//! The `walk` use case: one-pass file parsing, tree writing, and per-relation filling.

#[macro_use]
pub(crate) mod readers;
mod use_case;

pub(crate) mod factory;
#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod use_case_test;

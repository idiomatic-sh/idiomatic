//! The `walk` use case: one-pass file parsing, tree writing, and per-relation filling.

pub(crate) mod service;
pub(crate) mod use_case;

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod use_case_test;

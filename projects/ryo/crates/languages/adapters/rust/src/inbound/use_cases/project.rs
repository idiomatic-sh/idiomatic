//! The repository-level project use case: manifest parsing, module linking, and tests.

pub(crate) mod factory;
mod use_case;

#[cfg(test)]
mod fixtures;
#[cfg(test)]
mod use_case_test;

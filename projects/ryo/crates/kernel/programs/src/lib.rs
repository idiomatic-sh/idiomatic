#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]
#[cfg(test)]
pub(crate) use cases_test::{composition, graph, lower_fixture, prepare};

/// Bind prepared programs to a language and owner dictionary before workers start.
pub mod bind;
/// Shared unit-test helpers and local collaborator doubles.
#[cfg(test)]
mod cases;
/// Load compatible rule groups into shared prepared programs, admission, and coverage.
pub mod load;
/// Write and restore rule catalogs using a caller-selected plan codec.
pub mod program_snapshot;
/// Select a single program graph from caller-provided dependencies.
pub mod selection;

/// Construct a loader from the caller’s parser, planner, vocabulary and recorder.
pub mod factory;

// The shared planner assembly is available to all unit tests in this crate.
#[cfg(test)]
mod cases_test;

#[cfg(test)]
extern crate self as ryo_programs;

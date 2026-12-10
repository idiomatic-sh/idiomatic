//! Public cache store selectors for [`crate::resources::query::run::types::Linter`].

use super::composition::{build_at, build_at_silent, build_memory, build_memory_silent, build_off};
use crate::domain::cache::types::KeptRun;
use instrumentation::Instruments;
use std::path::PathBuf;

/// Returns a store that keeps nothing between rounds; suitable for single-call processes.
#[must_use = "pass the store into Linter::new or Linter::instrumented"]
pub fn off() -> impl KeptRun {
    build_off()
}

/// Returns an in-process store that reuses findings across repeated rounds on one `Linter`.
#[must_use = "pass the store into Linter::new or Linter::instrumented"]
pub fn memory() -> impl KeptRun {
    build_memory_silent()
}

/// Returns an in-process findings store instrumented with `kit`.
#[must_use = "pass the store into Linter::new or Linter::instrumented"]
pub fn memory_with<I>(kit: I) -> impl KeptRun
where
    I: Instruments,
{
    build_memory(kit)
}

/// Returns a persistent store at `directory` scoped to the running binary's build identity.
#[must_use = "pass the store into Linter::new or Linter::instrumented"]
pub fn at(directory: PathBuf) -> impl KeptRun {
    build_at_silent(directory)
}

/// Returns a persistent store at `directory` instrumented with `kit`.
#[must_use = "pass the store into Linter::new or Linter::instrumented"]
pub fn at_with<I>(directory: PathBuf, kit: I) -> impl KeptRun
where
    I: Instruments,
{
    build_at(directory, kit)
}

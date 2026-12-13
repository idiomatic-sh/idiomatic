//! Public cache store selectors for [`crate::resources::query::run::types::Linter`].

use super::composition::{
    build_at, build_at_silent, build_memory, build_memory_silent, build_off, build_off_with,
};
use super::connections::connect;
use super::types::{CachePoint, FileCache, MemoryCache, OffCache};
use crate::domain::cache::types::KeptRun;
// ignore: idiomatic.arch/no-concrete-collaborator-in-core - public SDK edge API names default uninstrumented type parameter
use instrumentation::{Instruments, Off as InstrumentsOff};
use std::path::PathBuf;

/// Returns a store that keeps nothing between rounds; suitable for single-call processes.
#[must_use = "pass the store into Linter::new or Linter::instrumented"]
pub fn off() -> OffCache<InstrumentsOff, impl KeptRun> {
    build_off()
}

/// Returns a discard store reporting its cache operations on the caller's kit.
#[must_use = "pass the store into Linter::new or Linter::instrumented"]
pub fn off_with<I>(kit: I) -> OffCache<I, impl KeptRun>
where
    I: Instruments,
{
    build_off_with(kit)
}

/// Returns an in-process store that reuses findings across repeated rounds on one `Linter`.
#[must_use = "pass the store into Linter::new or Linter::instrumented"]
pub fn memory() -> MemoryCache<InstrumentsOff, impl KeptRun> {
    build_memory_silent()
}

/// Returns an in-process findings store instrumented with `kit`.
#[must_use = "pass the store into Linter::new or Linter::instrumented"]
pub fn memory_with<I>(kit: I) -> MemoryCache<I, impl KeptRun>
where
    I: Instruments,
{
    kit.clone()
        .measure(CachePoint::Memory.into(), || build_memory(kit))
}

/// Returns a persistent store at `directory` scoped to the running binary's build identity.
#[must_use = "pass the store into Linter::new or Linter::instrumented"]
pub fn at(directory: PathBuf) -> FileCache<InstrumentsOff, impl KeptRun> {
    build_at_silent(connect(), directory)
}

/// Returns a persistent store at `directory` instrumented with `kit`.
#[must_use = "pass the store into Linter::new or Linter::instrumented"]
pub fn at_with<I>(directory: PathBuf, kit: I) -> FileCache<I, impl KeptRun>
where
    I: Instruments,
{
    build_at(connect(), directory, kit)
}

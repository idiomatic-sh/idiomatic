//! Language-neutral arena-indexed lexical scope & binding table service.
//!
//! Shared across parser-only language adapters (Go, Haskell, Bash, SQL, etc.) so no adapter
//! hand-rolls scope frames, symbol tables, read/write counters, or `Declaration`/`Shadowed` edges.

pub mod constants;
pub mod factory;
pub mod interface;
pub mod schema;
mod service;
#[cfg(test)]
mod service_test;

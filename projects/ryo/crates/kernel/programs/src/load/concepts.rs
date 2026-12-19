//! Selectable components of [`crate::load`].

/// Compute load-time admission flags and reverse reachability coverage from lowered plans.
pub mod admission;
/// Seed the load dictionary, prepare single-rule own plans, and assemble `Programs`.
pub mod assembly;
/// Parse compatible module catalogs once, group pack rules, and merge declared shapes.
pub mod catalog_parse;

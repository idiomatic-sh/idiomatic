//! Private sub-concepts of [`crate::load`].

/// Compute load-time admission flags and reverse reachability coverage from lowered plans.
pub(crate) mod admission;
/// Seed the load dictionary, prepare single-rule own plans, and assemble `Programs`.
pub(crate) mod assembly;
/// Parse compatible module catalogs once, group pack rules, and merge declared shapes.
pub(crate) mod catalog_parse;
/// Plain-data snapshot and validated restore for `Programs`.
pub(crate) mod snapshot;

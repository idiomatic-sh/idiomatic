//! Private sub-concepts of [`crate::load`].

/// Compute load-time admission flags and reverse reachability coverage from lowered plans.
pub(super) mod admission;
/// Seed the load dictionary, prepare single-rule own plans, and assemble `Programs`.
pub(super) mod assembly;
/// Parse compatible module catalogs once, group pack rules, and merge declared shapes.
pub(super) mod catalog_parse;
/// Plain-data snapshot and validated restore for `Programs`.
pub(crate) mod snapshot;

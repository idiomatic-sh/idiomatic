//! Constants for content-screen prerequisite clauses.

/// Maximum number of clauses retained per rule component.
pub(crate) const CLAUSE_CAP: usize = 32_usize;

/// Prefix marking a kind term inside a raw prerequisite clause.
pub(crate) const KIND_PREFIX: &str = "k:";

/// Prefix marking a field term inside a raw prerequisite clause.
pub(crate) const FIELD_PREFIX: &str = "f:";

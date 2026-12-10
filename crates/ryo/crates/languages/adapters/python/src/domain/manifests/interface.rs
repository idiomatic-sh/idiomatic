//! The `manifests` concept's interface: manifest-backed project relations.

use ryo_language::Relation;

/// Interface for querying Python's manifest-backed project relations.
pub(crate) trait Manifests {
    /// Returns all manifest-backed catalog relations supported by Python.
    fn relations(&self) -> &'static [Relation];
}

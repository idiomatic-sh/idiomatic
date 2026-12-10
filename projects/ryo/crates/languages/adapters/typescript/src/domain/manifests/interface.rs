//! Contract for querying TypeScript's manifest-backed project relations.

use ryo_language::Relation;

/// Interface returning all manifest-backed catalog relations implemented by TypeScript.
pub(crate) trait Manifests {
    /// Returns all manifest-backed catalog relations supported by TypeScript.
    fn relations(&self) -> &'static [Relation];
}

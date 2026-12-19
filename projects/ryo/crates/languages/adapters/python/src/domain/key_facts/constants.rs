//! Merged module definitions.

/// The parser supplied incomplete syntax or a required literal payload was unavailable.
pub(crate) const INCOMPLETE: &str =
    "constant keys require complete syntax and parser-owned literal payloads";

/// The retained index could not store all keys.
pub(crate) const STORAGE_REFUSED: &str = "insufficient memory to retain all keys";

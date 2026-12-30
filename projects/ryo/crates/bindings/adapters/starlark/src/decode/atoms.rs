//! Low-level Starlark value extractors and closed scalar enum conversions.

/// Starlark dict, list, and scalar reader helpers.
pub(crate) mod codec;
/// Pure data wrappers and 1-to-1 `TryFrom` conversions for closed enum wire spellings.
pub(crate) mod schema;

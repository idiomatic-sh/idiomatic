//! Mutable dictionary storage.
#![expect(
    clippy::field_scoped_visibility_modifiers,
    reason = "services within the crate share storage whose layout stays private to external callers"
)]

use crate::lookup::types::{FrozenDictionary, Words};

/// Worker-owned additions over an immutable base.
#[derive(Debug)]
pub struct Dictionary {
    /// Shared frozen prefix.
    pub(crate) base: FrozenDictionary,
    /// Writable suffix.
    pub(crate) own: Words,
}

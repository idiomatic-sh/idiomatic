//! The versioned Python builtin inventory.

use super::types::Builtin;

/// Stream the versioned builtins in catalog order.
pub(crate) trait QualificationServicePort {
    /// Append each canonical name and its introduction version.
    fn builtin_rows(&self, rows: &mut impl Extend<Builtin>);
}

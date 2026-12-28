//! Field-code encoding port for Haskell syntax trees.

use crate::domain::labels::types::Field;
use ryo_language::FieldCode;

/// Maps Haskell grammar `Field` variants to stable `FieldCode`s.
pub(crate) trait NodeServicePort: Send + Sync {
    /// Encode `field` as its stable `FieldCode`.
    fn field_code(&self, field: Field) -> FieldCode;
}

//! Contract for encoding Bash grammar fields into `FieldCode`.

use crate::domain::labels::types::Field;
use ryo_language::FieldCode;

/// Encodes a Bash `Field` into its dense `FieldCode`.
pub(crate) trait NodeServicePort: Send + Sync {
    /// Map `field` to its stable `FieldCode`.
    fn field_code(&self, field: Field) -> FieldCode;
}

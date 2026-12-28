//! The `node` concept's interface: ASDL field code coordinates.

use crate::domain::labels::types::Field;
use ryo_language::FieldCode;

/// Convert ASDL field names to the codes used by the syntax tree.
pub(crate) trait NodeServicePort {
    /// The field code the node table holds for a field: the number of the field in the language's vocabulary, zero for none.
    #[must_use = "returns a value that should be used by the caller"]
    fn field_code(&self, field: Field) -> FieldCode;
}

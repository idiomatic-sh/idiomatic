//! Port encoding Elixir `Field` variants into `FieldCode`s.

use crate::domain::labels::types::Field;
use ryo_language::FieldCode;

/// Field-code encoding contract for Elixir AST edges.
pub(crate) trait NodeServicePort: Send + Sync + 'static {
    /// Convert a typed Elixir `Field` to its dense `FieldCode`.
    fn field_code(&self, field: Field) -> FieldCode;
}

//! Contract for the `roles` domain concept.

use super::types::AstField;
use crate::domain::file_view::types::WalkedTree;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::NameText;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
/// Operations for Go `go/ast` field roles.
pub(crate) trait RolesServicePort {
    /// Encodes `field` into its element-table `FieldCode`.
    fn field_bits(&self, field: AstField) -> FieldCode;
    /// Returns the kebab-case field name for `field`.
    fn field_name(&self, field: AstField) -> NameText<'static>;
    /// The names indexed by the same field codes this classifier writes.
    fn vocabulary(&self) -> FieldNames;

    /// Populate the written tree's field column in place. A length mismatch leaves it untouched and returns zero.
    fn classify(&self, tree: &WalkedTree<'_>, fields: &mut [FieldCode]) -> Count;
}

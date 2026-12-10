//! The `labels` concept's interface.

use super::types::Field;

/// The `labels` concept interface.
pub(crate) trait Labels {
    /// The number the element table holds for a role.
    #[must_use = "caller writes this field code into the file tree"]
    fn field_bits(&self, field: Field) -> ryo_language::FieldCode;

    /// A role's name, in kebab case: text that leaves the engine.
    #[must_use = "caller registers this field name in the walk vocabulary"]
    fn field_name(&self, field: Field) -> ryo_language::NameText<'static>;

    /// Every role, in the order of their numbers.
    fn fields(&self) -> impl Iterator<Item = Field>;
}

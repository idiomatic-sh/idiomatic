//! The `labels` concept's interface.

use super::types::Field;

/// The `labels` concept interface.
pub(crate) trait Labels {
    /// Collect the complete field vocabulary for the registering walk.
    type Vocabulary<'i, I: ryo_language::Instruments + 'i>: OrderedFieldNames;
    /// Borrow the walk kit once for all field names.
    fn vocabulary<'i, I>(&self, instruments: &'i I) -> Self::Vocabulary<'i, I>
    where
        I: ryo_language::Instruments;

    /// The number the element table holds for a role.
    #[must_use = "caller writes this field code into the file tree"]
    fn field_bits(&self, field: Field) -> ryo_language::FieldCode;

    /// A role's name, in kebab case: text that leaves the engine.
    #[must_use = "caller registers this field name in the walk vocabulary"]
    fn field_name(&self, field: Field) -> ryo_language::NameText<'static>;

    /// Every role, in the order of their numbers.
    fn fields(&self) -> impl Iterator<Item = Field>;
}

/// Publish the field vocabulary in file-tree code order.
pub(crate) trait OrderedFieldNames {
    /// Include the no-field role at code zero.
    fn names(&self) -> ryo_language::FieldNames;
}

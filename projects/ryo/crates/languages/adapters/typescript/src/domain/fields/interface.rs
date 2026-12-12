//! Contract for TypeScript grammar field codes, names, and iteration.

use super::types::Field;
use ryo_language::{FieldCode, NameText};

/// Operations computing field codes and names for TypeScript grammar roles.
pub(crate) trait Fields {
    /// Builds the field vocabulary for one walk.
    type Vocabulary<'i, I: ryo_language::Instruments + 'i>: OrderedFieldNames;
    /// Borrow the registering walk's kit.
    fn vocabulary<'i, I>(&self, instruments: &'i I) -> Self::Vocabulary<'i, I>
    where
        I: ryo_language::Instruments;

    /// Numeric field code stored in the file tree for `field`.
    fn field_bits(&self, field: Field) -> FieldCode;

    /// Kebab-case vocabulary name for `field`.
    fn field_name(&self, field: Field) -> NameText<'static>;

    /// Iterates every field role in ascending numeric order.
    fn fields(&self) -> impl Iterator<Item = Field>;
}

/// Publishes role names in the file tree's field code order.
pub(crate) trait OrderedFieldNames {
    /// Collect the complete ordered vocabulary.
    fn names(&self) -> ryo_language::FieldNames;
}

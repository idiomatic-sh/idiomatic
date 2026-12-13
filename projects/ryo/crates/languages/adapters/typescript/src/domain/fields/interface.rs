//! Contract for TypeScript grammar field codes, names, and iteration.

use super::types::Field;
use ryo_language::{FieldCode, NameText};

/// Operations computing field codes and names for TypeScript grammar roles.
pub(crate) trait Fields {
    /// Ordered vocabulary of the selected grammar.
    type Vocabulary<I: ryo_language::Instruments>: OrderedFieldNames<Kit = I, Grammar = Self>;

    /// Numeric field code stored in the file tree for `field`.
    fn field_bits(&self, field: Field) -> FieldCode;

    /// Kebab-case vocabulary name for `field`.
    fn field_name(&self, field: Field) -> NameText<'static>;

    /// Iterates every field role in ascending numeric order.
    fn fields(&self) -> impl Iterator<Item = Field>;
}

/// Publishes role names in the file tree's field code order.
pub(crate) trait OrderedFieldNames {
    /// Worker recorder.
    type Kit: ryo_language::Instruments;
    /// Grammar roles in field code order.
    type Grammar: Fields;
    /// Bind the selected collaborators once for this worker.
    fn new(instruments: Self::Kit, fields: Self::Grammar) -> Self;

    /// Collect the complete ordered vocabulary.
    fn names(&self) -> ryo_language::FieldNames;
}

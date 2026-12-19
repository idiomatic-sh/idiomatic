//! Contract for assigning Rust grammar field roles to elements under their parents.
use crate::domain::labels::types::Field;
use crate::domain::syntax::types::{Leaf, TokenBitWord};
use ryo_language::FieldCode;
use ryo_language::FileColumns;
use ryo_language::Instruments as InstrumentsPort;
use ryo_language::Position;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;

/// Assign roles to the completed syntax tree of one file.
pub(crate) trait FieldsServicePort {
    /// Recorder type chosen for the walk.
    type Instruments: InstrumentsPort;

    /// Numeric field code used to index the vocabulary.
    fn field_bits(&self, field: Field) -> FieldCode;

    /// Whether a recorded element is a token or node.
    fn leaf_at(&self, token_bits: &[TokenBitWord], at: Position) -> Leaf;

    /// The vocabulary indexed by the codes written by this classifier.
    fn vocabulary(&self) -> FieldNames;

    /// Bind this file's token mask for the duration of the tree's field pass.
    fn classify<'a>(
        &'a self,
        token_bits: &'a [TokenBitWord],
    ) -> impl Fn(&FileColumns, Position) -> FieldCode + 'a;
}

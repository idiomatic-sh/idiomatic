//! The `standard_format_spec` concept's interface.
use super::types::{
    FStringInput, FormatSpecText, NestedFields, StandardFormatTarget, StandardSpecOutcome,
};
use crate::domain::format_syntax::types::FormatCharacter;
use ryo_language::Dictionary;
use ryo_language::FormatSpecificationRow;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::RowsServicePort as Rows;
use ryo_language::Symbol;

/// The `standard_format_spec` concept interface.
pub(crate) trait StandardFormatSpecServicePort {
    /// The label of an outcome, as the relation names it.
    fn label(&self, outcome: StandardSpecOutcome) -> NameText<'static>;

    /// Observe the standard mini-language only after the replacement-field grammar established
    /// whether nested fields are present. A custom value type may accept any text independently.
    #[must_use = "returns a value that should be used by the caller"]
    fn recognize(
        &self,
        raw: FormatSpecText<'_>,
        nested: NestedFields,
        target: StandardFormatTarget,
    ) -> StandardSpecOutcome;

    /// A conversion as a word of the file; the word of no text for none.
    fn conversion_word(
        &self,
        words: &mut Dictionary,
        conversion: Option<FormatCharacter>,
    ) -> Symbol;

    /// The presentation type an invalid specification names, as a word of the file; the word of no text for any other outcome.
    fn invalid_type_word(&self, words: &mut Dictionary, outcome: StandardSpecOutcome) -> Symbol;

    /// Recorder shared across requests.
    type Recorder: Instruments;
    /// Retain the selected kit on the projection.
    fn instruments(&self) -> &Self::Recorder;
    /// Bind the chosen row destination for one projection.
    type Projection<'a, Out>: From<(&'a Self, &'a mut Out)>
        + StandardFormatSpecProjectionServicePort<Out>
    where
        Self: 'a,
        Out: 'a;
}
/// Write directly to the bound destination.
pub(crate) trait StandardFormatSpecProjectionServicePort<Out> {
    /// Stream each f-string's fields in source order.
    fn fstring_rows(&mut self, input: FStringInput<'_, '_>, words: &mut Dictionary)
    where
        Out: Rows<FormatSpecificationRow>;
}

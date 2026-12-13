//! The `standard_format_spec` concept's interface.

use super::types::{FormatSpecText, NestedFields, StandardFormatTarget, StandardSpecOutcome};

/// The `standard_format_spec` concept interface.
pub(crate) trait StandardFormatSpec {
    /// Batch projection tied to the lifetime of the worker.
    type Writer<'i, I: ryo_language::Instruments + 'i>: WriteFString;
    /// Bind the kit for field analysis and row emission.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

    /// The label of an outcome, as the relation names it.
    fn label(&self, outcome: StandardSpecOutcome) -> ryo_language::NameText<'static>;

    /// A conversion as a word of the file; the word of no text for none.
    fn conversion_word(
        &self,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        conversion: Option<crate::domain::format_syntax::types::FormatCharacter>,
    ) -> ryo_language::Symbol;

    /// The presentation type an invalid specification names, as a word of the file; the word of no text for any other outcome.
    fn invalid_type_word(
        &self,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        outcome: StandardSpecOutcome,
    ) -> ryo_language::Symbol;

    /// Observe the standard mini-language only after the replacement-field grammar established
    /// whether nested fields are present. A custom value type may accept any text independently.
    #[must_use = "returns a value that should be used by the caller"]
    fn recognize(
        &self,
        raw: FormatSpecText<'_>,
        nested: NestedFields,
        target: StandardFormatTarget,
    ) -> StandardSpecOutcome;
}

/// Emit standard format specifications for a complete f-string batch.
pub(crate) trait WriteFString {
    /// Stream each f-string's fields in source order.
    fn fstring_rows(
        &self,
        input: super::types::FStringInput<'_, '_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::FormatSpecificationRow>,
    );
}

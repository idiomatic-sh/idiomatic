//! The `format_syntax` concept's interface.

use super::types::{
    DynamicInput, ErrorParts, FormatArgument, FormatParseResult, FormatQuantityMode,
    PercentOutcome, Summarized,
};
use super::types::{FlagRecognition, FlagSpelling, FormatCharacter, FormatFlags, FormatProperty};
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::types::SyntaxFile;

/// The `format_syntax` concept interface.
pub(crate) trait FormatSyntax {
    /// Writer for one request, borrowing the same worker kit as the reader.
    type Writer<'i, I: ryo_language::Instruments + 'i>: WriteFormats;
    /// Bind a writer for the requested projection.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

    /// Returns the parse summary and its stable outcome label.
    fn summary_of(&self, result: Option<&FormatParseResult>, unknown: DynamicInput) -> Summarized;

    /// Returns the error category, character and scalar index, or empty defaults.
    fn error_parts(&self, result: Option<&FormatParseResult>) -> ErrorParts;

    /// Converts a format property to the relation's typed flag.
    fn property_flag(&self, property: FormatProperty) -> ryo_language::Flag;

    /// Names how a field obtains its width or precision.
    fn quantity_mode(&self, value: FormatQuantityMode) -> ryo_language::NameText<'static>;

    /// Names how a field selects its argument.
    fn argument_kind(&self, argument: &FormatArgument) -> ryo_language::NameText<'static>;

    /// Returns the mapping key a field selects, or none.
    fn mapping_key<'a>(&self, argument: &'a FormatArgument) -> ryo_language::NameText<'a>;

    /// Retain one recognized grammar flag; false leaves the cursor at the next grammar component.
    fn insert_flag(&self, flags: &mut FormatFlags, character: FormatCharacter) -> FlagRecognition;

    /// Unique flag characters in ASCII order, with no allocation or semantic simplification.
    fn flag_text(&self, flags: FormatFlags) -> FlagSpelling;
}

/// Project the grammar into the requested rows on demand.
pub(crate) trait WriteFormats {
    /// Stream all `FormatParse` rows.
    fn parse_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        outcomes: impl Iterator<Item = PercentOutcome>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        rows: &mut impl ryo_language::Rows<ryo_language::FormatParseRow>,
    );
    /// Stream all `FormatField` rows.
    fn field_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        outcomes: impl Iterator<Item = PercentOutcome>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        rows: &mut impl ryo_language::Rows<ryo_language::FormatFieldRow>,
    );
}

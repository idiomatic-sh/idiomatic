//! The types of the brace-format readers.
use crate::domain::format_syntax::types::DynamicInput;
use crate::domain::raw_format::types::BraceFormatResult;
use ryo_language::Integer;
use ryo_language::NameText;
use ryo_language::Position;

/// The stable outcome and error labels of one source string.
#[derive(Clone, Copy)]
pub(crate) struct OutcomeLabels {
    /// How the string parsed.
    pub outcome: NameText<'static>,
    /// The malformed-error category, or `none`.
    pub error: NameText<'static>,
}

/// The automatic, indexed, keyword and nested-field counts of one parsed string.
#[derive(Clone, Copy)]
pub(crate) struct FieldCounts {
    /// Automatically numbered fields.
    pub automatic: Integer,
    /// Explicitly indexed fields.
    pub indexed: Integer,
    /// Keyword fields.
    pub keyword: Integer,
    /// Fields nested in a format specification.
    pub nested: Integer,
}

/// A known brace parse or an interpolated value at its source node.
pub(crate) struct BraceOutcome {
    /// Source node.
    pub(crate) id: Position,
    /// Result for a fully known string.
    pub(crate) parsed: Option<BraceFormatResult>,
    /// Whether interpolation prevented parsing.
    pub(crate) unknown: DynamicInput,
}

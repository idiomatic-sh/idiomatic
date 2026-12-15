//! The types of the brace-format readers.
use ryo_language::{Integer, NameText};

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

//! The types of the brace-format readers.

/// The stable outcome and error labels of one source string.
#[derive(Clone, Copy)]
pub(crate) struct OutcomeLabels {
    /// How the string parsed.
    pub outcome: ryo_language::NameText<'static>,
    /// The malformed-error category, or `none`.
    pub error: ryo_language::NameText<'static>,
}

/// The automatic, indexed, keyword and nested-field counts of one parsed string.
#[derive(Clone, Copy)]
pub(crate) struct FieldCounts {
    /// Automatically numbered fields.
    pub automatic: ryo_language::Integer,
    /// Explicitly indexed fields.
    pub indexed: ryo_language::Integer,
    /// Keyword fields.
    pub keyword: ryo_language::Integer,
    /// Fields nested in a format specification.
    pub nested: ryo_language::Integer,
}

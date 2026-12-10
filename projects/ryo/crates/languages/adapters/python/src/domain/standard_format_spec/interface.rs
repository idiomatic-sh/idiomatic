//! The `standard_format_spec` concept's interface.

use super::types::{FormatSpecText, NestedFields, StandardFormatTarget, StandardSpecOutcome};

/// The `standard_format_spec` concept interface.
pub(crate) trait StandardFormatSpec {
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

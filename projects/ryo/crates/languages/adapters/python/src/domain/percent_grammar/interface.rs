//! Parse a decoded percent format string without interpreting Python escapes.

use super::types::Failure;
use crate::domain::format_syntax::types::{FormatInput, ParsedFormat};

/// Parse decoded percent strings before translating the grammar's failures.
pub(crate) trait PercentGrammarServicePort {
    /// Parse all conversions and retain their ordered argument consumption summary.
    ///
    /// # Errors
    ///
    /// Return the grammar diagnostic for an invalid field. Report allocation failure separately.
    fn parse_percent_string(&self, input: FormatInput<'_>) -> Result<ParsedFormat, Failure>;
}

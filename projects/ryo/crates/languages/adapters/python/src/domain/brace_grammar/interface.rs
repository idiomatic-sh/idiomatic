//! Parse a decoded brace format string without interpreting Python escapes.

use crate::domain::format_syntax::types::FormatInput;
use crate::domain::raw_format::types::{BraceFormatError, ParsedBraceFormat};

/// Parse replacement fields before translating failures to language outcomes.
pub(crate) trait BraceGrammarServicePort {
    /// Parse a complete decoded format string with nested field provenance.
    ///
    /// # Errors
    ///
    /// Return the grammar diagnostic for an invalid field.
    fn parse_braces(&self, input: FormatInput<'_>) -> Result<ParsedBraceFormat, BraceFormatError>;
}

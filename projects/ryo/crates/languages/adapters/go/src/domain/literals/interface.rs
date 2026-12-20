//! Contract for the `literals` domain concept.

use super::types::{DecodedString, StringOccurrence, UnquotedLiteral, Written};
/// Operations for decoding Go string literals.
pub(crate) trait LiteralTextServicePort {
    /// Decodes a Go interpreted or raw string literal; returns `Invalid` if it is not valid UTF-8.
    fn unquoted<'a>(&self, literal: Written<'a>) -> UnquotedLiteral<'a>;
}

/// Decodes a stream without retaining the unquoted values.
pub(crate) trait LiteralsServicePort: LiteralTextServicePort {
    /// Forwards one result per spelling in order, including non-text values.
    fn decode_strings<'s>(
        &'s self,
        strings: impl Iterator<Item = StringOccurrence<'s>> + 's,
    ) -> impl Iterator<Item = DecodedString<'s>> + 's;
}

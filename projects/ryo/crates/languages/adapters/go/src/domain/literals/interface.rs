//! Contract for the `literals` domain concept.

use super::types::{Unquoted, Written};

/// Operations for decoding Go string literals.
pub(crate) trait Literals {
    /// Decodes a Go interpreted or raw string literal; returns `None` if it is not valid UTF-8.
    fn unquoted<'a>(&self, literal: Written<'a>) -> Option<Unquoted<'a>>;
}

/// Decodes a stream without retaining the unquoted values.
pub(crate) trait DecodeStrings {
    /// Forwards one result per spelling in order, including non-text values.
    fn decode_strings<'s>(
        &'s self,
        strings: impl Iterator<Item = super::types::StringOccurrence<'s>> + 's,
    ) -> impl Iterator<Item = (ryo_language::Position, Option<Unquoted<'s>>)> + 's;
}

//! Contract for the `literals` domain concept.

use super::types::{Unquoted, Written};

/// Operations for decoding Go string literals.
pub(crate) trait Literals {
    /// Decodes a Go interpreted or raw string literal; returns `None` if it is not valid UTF-8.
    fn unquoted<'a>(&self, literal: Written<'a>) -> Option<Unquoted<'a>>;
}

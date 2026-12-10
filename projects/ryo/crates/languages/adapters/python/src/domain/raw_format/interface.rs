//! The `raw_format` concept's interface.

use super::types::{RawFormatBody, RawFormatToken};

/// The `raw_format` concept interface.
pub(crate) trait RawFormat {
    /// Check the ordinary string-token envelope and borrow its raw body unchanged.
    fn body<'a>(&self, token: RawFormatToken<'a>) -> Option<RawFormatBody<'a>>;
}

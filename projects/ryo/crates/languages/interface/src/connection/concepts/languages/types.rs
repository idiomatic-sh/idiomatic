//! Plain collection of linked `LanguageConnection` values.

use crate::connection::types::LanguageConnection;

/// Ordered list of linked languages passed to the `LanguagePort` factory.
#[derive(Debug)]
pub struct Languages<W, P>(pub Vec<LanguageConnection<W, P>>);

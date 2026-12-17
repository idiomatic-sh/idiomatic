//! Plain collection of linked `LanguageConnection` values.

use crate::connection::concepts::language_connection::types::LanguageConnection;

/// Ordered list of linked languages passed to the `LanguagePort` factory.
#[derive(Debug)]
pub struct Languages<W, P>(pub Vec<LanguageConnection<W, P>>);

impl<W, P> Clone for Languages<W, P> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<W, P> Default for Languages<W, P> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

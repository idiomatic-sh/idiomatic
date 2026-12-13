//! Plain collection of linked `LanguageConnection` values.

use crate::connection::concepts::language_connection::types::LanguageConnection;

/// Ordered list of linked languages passed to the `LanguagePort` factory.
#[derive(Clone, Debug)]
pub struct Languages<I>(pub Vec<LanguageConnection<I>>);

impl<I> Default for Languages<I> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

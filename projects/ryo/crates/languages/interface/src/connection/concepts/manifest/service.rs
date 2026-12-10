//! Crate-internal constructors and accessors for `Support`.

use super::types::{Support, SupportAnswer};
use ryo_relations::AbsenceCause;

impl<T> Support<T> {
    /// Constructs a supported verdict inside the crate.
    #[inline]
    pub(crate) const fn reads(value: T) -> Self {
        Self(SupportAnswer::Reads(value))
    }

    /// Constructs an absent verdict inside the crate.
    #[inline]
    pub(crate) const fn absent(cause: AbsenceCause) -> Self {
        Self(SupportAnswer::NotInThisLanguage(cause))
    }

    /// Borrows the internal verdict inside the crate.
    #[inline]
    pub(crate) const fn as_answer(&self) -> &SupportAnswer<T> {
        &self.0
    }
}

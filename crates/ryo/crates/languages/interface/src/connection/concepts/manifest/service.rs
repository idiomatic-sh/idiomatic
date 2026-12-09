//! Crate-internal constructors and accessors for `Support`.

use super::types::{Support, SupportAnswer, wrap_support};
use ryo_relations::AbsenceCause;

impl<T> Support<T> {
    /// Constructs a supported verdict inside the crate.
    #[inline]
    pub(crate) const fn reads(value: T) -> Self {
        wrap_support(SupportAnswer::Reads(value))
    }

    /// Constructs an absent verdict inside the crate.
    #[inline]
    pub(crate) const fn absent(cause: AbsenceCause) -> Self {
        wrap_support(SupportAnswer::NotInThisLanguage(cause))
    }

    /// Borrows the internal verdict inside the crate.
    #[inline]
    pub(crate) fn as_answer(&self) -> &SupportAnswer<T> {
        self.as_ref()
    }
}

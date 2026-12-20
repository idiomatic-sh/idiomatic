//! The `constant_numbers` concept's interface.

use crate::domain::constant_numbers::types::{Binary64, NegatedKey, RealKey};

/// The `constant_numbers` concept interface.
pub(crate) trait ConstantNumbersServicePort {
    /// Normalize a float to an integer only when a bounded conversion round-trips exactly.
    #[must_use = "returns a value that should be used by the caller"]
    fn float_key(&self, value: Binary64) -> RealKey;

    /// Negate one exact integer or IEEE float key.
    #[must_use = "returns a value that should be used by the caller"]
    fn negate(&self, value: RealKey) -> NegatedKey;

    /// Convert a real key back to its floating value for complex literal composition.
    #[must_use = "returns a value that should be used by the caller"]
    fn to_float(&self, value: RealKey) -> Binary64;
}

//! Service contract for IEEE-754 binary64 numeric literal exactness checks.

use ryo_language::author::concepts::decoded::types::FloatBits;
use ryo_language::{Flag, NameText};

/// Checks whether a written numeric literal spelling represents its binary64 value without rounding.
pub(crate) trait DecodedServicePort {
    /// Return [`Flag::Raised`] when `written` equals the IEEE-754 binary64 value `bits` exactly.
    fn exact_digits(&self, written: NameText<'_>, bits: FloatBits) -> Flag;
}

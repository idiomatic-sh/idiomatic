//! Buffer capacities and IEEE-754 binary64 bit-layout constants for numeric exactness checks.

use ryo_language::Count;

/// Profiling point recorded when checking numeric literal exactness.
pub(super) const EXACT_DIGITS_POINT: &str =
    "ryo_typescript::domain::decoded::service::DecodedService.exact_digits";

/// Internal stack array capacity for formatting one finite binary64 value during exactness checks.
pub(super) const FLOAT_TEXT_CAPACITY: usize = 350;

/// Maximum bytes needed to hold any exact numeric literal's significant digits plus base prefix.
pub(crate) const WRITTEN_DIGITS_BYTES: Count = Count(1026_usize);

/// Maximum decimal significant digits compared for exactness.
pub(super) const PRINTED_DIGITS_LIMIT: usize = 100;

/// Bits represented by one hexadecimal digit.
pub(super) const HEX_DIGIT_BITS: u32 = 4;

/// Bits represented by one octal digit.
pub(super) const OCTAL_DIGIT_BITS: u32 = 3;

/// Bits represented by one binary digit.
pub(super) const BINARY_DIGIT_BITS: u32 = 1;

/// Stored explicit fraction bits in an IEEE-754 binary64 value.
pub(super) const MANTISSA_BITS: u32 = 52;

/// Bit mask covering the explicit binary64 mantissa field.
pub(super) const MANTISSA_MASK: u64 = (1_u64 << MANTISSA_BITS) - 1_u64;

/// Bit mask covering the shifted binary64 biased exponent field.
pub(super) const EXPONENT_MASK: u64 = 0x7ff_u64;

/// Bias applied to the binary64 exponent field.
pub(super) const EXPONENT_BIAS: i64 = 1023;

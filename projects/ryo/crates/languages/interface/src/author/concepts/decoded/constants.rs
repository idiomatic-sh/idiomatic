//! Buffer capacities and IEEE-754 binary64 bit-layout constants.

use ryo_table::Count;
use ryo_table::table::service::count_from_le_bytes;

/// Internal stack array capacity for formatting one finite binary64 value plus `.0`.
pub(super) const FLOAT_TEXT_CAPACITY: usize = 350;

/// Maximum bytes needed to spell any finite binary64 value with `.0` suffix on the stack.
pub const FLOAT_TEXT_BYTES: Count = count_from_le_bytes(FLOAT_TEXT_CAPACITY.to_le_bytes());

/// Maximum bytes needed to hold any exact numeric literal's significant digits plus base prefix.
pub const WRITTEN_DIGITS_BYTES: Count = count_from_le_bytes(1026_usize.to_le_bytes());

/// Suffix appended to whole-valued finite binary64 spellings so they remain floats.
pub(super) const FLOAT_SUFFIX: &[u8] = b".0";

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

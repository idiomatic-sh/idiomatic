//! Numeric kinds and decoding rules for Rust literals.
use super::types::Radix;

/// The numeric kind of an integer literal.
pub(crate) const INTEGER_NUMBER: &str = "integer";
/// The numeric kind of a float literal, a binary64 value.
pub(crate) const FLOAT_NUMBER: &str = "float";

/// Rust defaults unconstrained integer operands to 32-bit signed integers.
pub(crate) const I32_SUFFIX: &str = "i32";

/// Unsigned integers with the same bit width as the default signed type.
pub(crate) const U32_SUFFIX: &str = "u32";

/// The suffixes that make a numeric literal an integer of a type.
pub(crate) const INTEGER_SUFFIXES: [&str; 12] = [
    "u8", "i8", "u16", "i16", U32_SUFFIX, I32_SUFFIX, "u64", "i64", "u128", "i128", "usize",
    "isize",
];

/// The suffix of a 32-bit float, whose value is rounded to `f32` before it is written as binary64.
pub(crate) const F32_SUFFIX: &str = "f32";

/// The suffix of a 64-bit float.
pub(crate) const F64_SUFFIX: &str = "f64";

/// The prefixes of the integer literals in another base than ten, each with its base.
pub(crate) const BASES: [(&str, u32); 3] = [("0x", 16), ("0o", 8), ("0b", 2)];

/// The base of an integer literal written without a prefix.
pub(crate) const DECIMAL: Radix = Radix(10);

/// Stack buffer capacity matching `WRITTEN_DIGITS_BYTES` for formatting written float digits.
pub(super) const WRITTEN_DIGITS_CAPACITY: usize = 1026;

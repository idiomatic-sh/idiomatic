//! IEEE-754 binary64 exact-representation verifier for TypeScript numeric literals.

use super::constants::{
    BINARY_DIGIT_BITS, EXACT_DIGITS_POINT, EXPONENT_BIAS, EXPONENT_MASK, FLOAT_TEXT_CAPACITY,
    HEX_DIGIT_BITS, MANTISSA_BITS, MANTISSA_MASK, OCTAL_DIGIT_BITS, PRINTED_DIGITS_LIMIT,
};
use super::interface::DecodedServicePort;
use super::types::{DigitBitWidth, PrefixedDigits};
use ryo_language::author::concepts::decoded::types::FloatBits;
use ryo_language::author::types::ByteSlice;
use ryo_language::{Flag, Instruments, NameText, PointName};

/// Profiled IEEE-754 binary64 exactness verifier.
#[derive(Clone, Debug)]
pub(super) struct DecodedService<I> {
    /// Recorder selected when constructing the TypeScript provider.
    instruments: I,
}

impl<I: Instruments> DecodedService<I> {
    /// Bind `instruments` once before checking any literals.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> DecodedServicePort for DecodedService<I> {
    fn exact_digits(&self, written: NameText<'_>, bits: FloatBits) -> Flag {
        self.instruments
            .measure_leaf(PointName::from(EXACT_DIGITS_POINT), || {
                match <&str>::from(written).as_bytes() {
                    [b'0', b'x' | b'o' | b'b', ..] => prefixed_exact(written, bits),
                    _ => decimal_exact(written, bits),
                }
            })
    }
}

/// Checks whether a decimal spelling matches `bits` printed to the same significant digits.
fn decimal_exact(written: NameText<'_>, bits: FloatBits) -> Flag {
    let value = f64::from_bits(u64::from(bits)).abs();
    let bytes = <&str>::from(written).as_bytes();
    let mut decimal_point = false;
    for byte in bytes {
        match byte {
            b'0'..=b'9' => {}
            b'.' if !decimal_point => decimal_point = true,
            _ => return Flag::Lowered,
        }
    }
    let digits = || bytes.iter().filter(|byte| byte.is_ascii_digit());
    let Some(first) = digits().position(|byte| *byte != b'0') else {
        return if value == 0.0_f64 {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    };
    let end = if decimal_point {
        digits().count()
    } else {
        digits()
            .enumerate()
            .filter(|(_, byte)| **byte != b'0')
            .last()
            .map_or(first, |(at, _)| at)
            + 1_usize
    };
    let significant = end.saturating_sub(first);
    if significant == 0_usize
        || significant > PRINTED_DIGITS_LIMIT
        || !value.is_finite()
        || value == 0.0_f64
    {
        return Flag::Lowered;
    }
    let mut formatted = String::with_capacity(FLOAT_TEXT_CAPACITY);
    if core::fmt::write(&mut formatted, format_args!("{value:.0$e}", significant - 1_usize)).is_err()
    {
        return Flag::Lowered;
    }
    let printed = formatted
        .as_bytes()
        .iter()
        .take_while(|byte| **byte != b'e')
        .filter(|byte| byte.is_ascii_digit());
    if printed.eq(digits().skip(first).take(significant)) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Splits a `0x`/`0o`/`0b` prefixed integer literal into its bit width and digit bytes.
fn parse_prefix(bytes: ByteSlice<'_>) -> Result<PrefixedDigits<'_>, ByteSlice<'_>> {
    match <&[u8]>::from(bytes) {
        [b'0', b'x', digits @ ..] => Ok(PrefixedDigits {
            width: DigitBitWidth(HEX_DIGIT_BITS),
            digits: ByteSlice::from(digits),
        }),
        [b'0', b'o', digits @ ..] => Ok(PrefixedDigits {
            width: DigitBitWidth(OCTAL_DIGIT_BITS),
            digits: ByteSlice::from(digits),
        }),
        [b'0', b'b', digits @ ..] => Ok(PrefixedDigits {
            width: DigitBitWidth(BINARY_DIGIT_BITS),
            digits: ByteSlice::from(digits),
        }),
        _ => Err(bytes),
    }
}

/// Checks whether a `0x`, `0o`, or `0b` integer spelling equals `bits` without rounding.
fn prefixed_exact(written: NameText<'_>, bits: FloatBits) -> Flag {
    let value = f64::from_bits(u64::from(bits)).abs();
    let Ok(prefixed) = parse_prefix(ByteSlice::from(<&str>::from(written).as_bytes())) else {
        return Flag::Lowered;
    };
    let width = prefixed.width.0;
    let digits = <&[u8]>::from(prefixed.digits);
    let mut length = 0_i64;
    for byte in digits {
        let Some(digit) = char::from(*byte).to_digit(1_u32 << width) else {
            return Flag::Lowered;
        };
        length = if length > 0_i64 {
            length + i64::from(width)
        } else {
            i64::from(digit.bit_width())
        };
    }
    if length == 0_i64 {
        return if value == 0.0_f64 {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    }
    if !value.is_finite() || value == 0.0_f64 || value.fract() != 0.0_f64 {
        return Flag::Lowered;
    }
    let raw = value.to_bits();
    let mantissa = (raw & MANTISSA_MASK) | (1_u64 << MANTISSA_BITS);
    let zeros = mantissa.trailing_zeros();
    let significant = mantissa >> zeros;
    let significant_bits = significant.bit_width();
    let Ok(exponent) = i64::try_from((raw >> MANTISSA_BITS) & EXPONENT_MASK) else {
        return Flag::Lowered;
    };
    let trailing = exponent - EXPONENT_BIAS - i64::from(MANTISSA_BITS) + i64::from(zeros);
    if length != i64::from(significant_bits) + trailing {
        return Flag::Lowered;
    }
    let mut bit_index = 0_u32;
    let mut started = false;
    for byte in digits {
        let Some(digit) = char::from(*byte).to_digit(1_u32 << width) else {
            return Flag::Lowered;
        };
        if !started && digit == 0_u32 {
            continue;
        }
        let count = if started { width } else { digit.bit_width() };
        started = true;
        let expected_bits = if bit_index >= significant_bits {
            0_u64
        } else if let Some(below) = significant_bits.checked_sub(bit_index.saturating_add(count)) {
            (significant >> below) & ((1_u64 << count) - 1_u64)
        } else {
            let rem = significant_bits - bit_index;
            (significant & ((1_u64 << rem) - 1_u64)) << (count - rem)
        };
        let actual_bits = u64::from(digit) & ((1_u64 << count) - 1_u64);
        if actual_bits != expected_bits {
            return Flag::Lowered;
        }
        bit_index = bit_index.saturating_add(count);
    }
    Flag::Raised
}

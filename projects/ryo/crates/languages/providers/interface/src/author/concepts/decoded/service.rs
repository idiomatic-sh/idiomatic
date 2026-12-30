//! Worker-bound service implementing decoded property reads and binary64 formatting/exactness.
use super::constants::{
    BINARY_DIGIT_BITS, EXPONENT_BIAS, EXPONENT_MASK, FLOAT_SUFFIX, FLOAT_TEXT_CAPACITY,
    HEX_DIGIT_BITS, MANTISSA_BITS, MANTISSA_MASK, OCTAL_DIGIT_BITS, PRINTED_DIGITS_LIMIT,
};
use super::interface::DecodedServicePort;
use super::types::{DecodedText, FloatBits, FloatBuffer};
use crate::author::concepts::element_reads::types::{ElementPropertyKey, Elements};
use crate::author::types::ByteSlice;
use crate::connection::concepts::vocabulary::constants::EMPTY_STR;
use instrumentation::{Instruments, PointName};
use ryo_relations::cells::types::Flag;
use ryo_relations::description::types::PropertyId;
use ryo_relations::table::types::{NameText, Position};
use std::io::Write as _;

/// Bit width of one digit in a prefixed binary, octal, or hexadecimal literal.
#[derive(Clone, Copy, Debug)]
struct DigitBitWidth(u32);

/// Base prefix decomposition for a prefixed integer literal.
#[derive(Clone, Copy, Debug)]
struct PrefixedDigits<'a> {
    /// Bit width per digit (1, 3, or 4).
    width: DigitBitWidth,
    /// Digit bytes following the `0b`/`0o`/`0x` prefix.
    digits: ByteSlice<'a>,
}

/// Eight little-endian bytes representing an IEEE-754 binary64 bit pattern.
type FloatRawBytes = [u8; 8];

/// Borrowed byte slice over a `FloatBuffer`'s stack storage.
type FloatTextSlice = [u8];

impl FloatBits {
    /// Constructs `FloatBits` from eight little-endian bytes.
    #[inline]
    #[must_use = "discarding the decoded float bits drops the value"]
    pub const fn from_le_bytes(bytes: FloatRawBytes) -> Self {
        Self(u64::from_le_bytes(bytes))
    }
}

/// Shared property reader and binary64 decoder with the worker's recorder.
#[derive(Clone, Debug)]
pub(super) struct DecodedService<I: Instruments> {
    /// Recorder selected when registering the language.
    instruments: I,
}

impl<I: Instruments> DecodedService<I> {
    /// Bind the recorder once before reading any file.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> DecodedServicePort for DecodedService<I> {
    fn binary64_text<'b>(&self, bits: FloatBits, buffer: &'b mut FloatBuffer) -> NameText<'b> {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                // Retain the published replay point across the service rename.
                stringify!(Binary64Writer.binary64_text)
            )),
            || buffer.spell(bits),
        )
    }

    fn decoded_at<'e>(&self, elements: &'e Elements, at: Position) -> DecodedText<'e> {
        self.property_at(elements, at, PropertyId::from(0_u16))
    }

    fn exact_digits(&self, written: NameText<'_>, bits: FloatBits) -> Flag {
        match <&str>::from(written).as_bytes() {
            [b'0', b'x' | b'o' | b'b', ..] => prefixed_exact(written, bits),
            _ => decimal_exact(written, bits),
        }
    }

    fn property_at<'e>(
        &self,
        elements: &'e Elements,
        at: Position,
        property: PropertyId,
    ) -> DecodedText<'e> {
        let properties = &elements.decoded;
        let text = elements.decoded_text.as_slice();
        let target = ElementPropertyKey {
            element: at,
            property,
        };
        let Ok(index) = properties.binary_search_by_key(&target, |each| ElementPropertyKey {
            element: each.element,
            property: each.property,
        }) else {
            return DecodedText::Unrecorded;
        };
        let Some(entry) = properties.get(index) else {
            return DecodedText::Unrecorded;
        };
        let Ok(from) = usize::try_from(u32::from(entry.from)) else {
            return DecodedText::Unrecorded;
        };
        let Ok(to) = usize::try_from(u32::from(entry.to)) else {
            return DecodedText::Unrecorded;
        };
        let Some(bytes) = text.get(from..to) else {
            return DecodedText::Unrecorded;
        };
        match std::str::from_utf8(bytes) {
            Ok(valid) => DecodedText::Text(NameText::from(valid)),
            Err(_) => DecodedText::NotUtf8,
        }
    }
}

impl Elements {
    /// Create an empty element table.
    #[must_use = "discarding the empty element table drops the initialized storage"]
    pub const fn empty() -> Self {
        Self {
            decoded: Vec::new(),
            decoded_text: Vec::new(),
        }
    }
}

impl FloatBuffer {
    /// Create a zeroed decimal float formatting scratch buffer.
    #[inline]
    #[must_use = "discarding the empty float buffer drops the scratch storage"]
    pub const fn empty() -> Self {
        Self([0_u8; FLOAT_TEXT_CAPACITY])
    }

    /// Write the canonical decimal spelling directly into caller-owned storage.
    fn spell(&mut self, bits: FloatBits) -> NameText<'_> {
        let value = f64::from_bits(u64::from(bits));
        let storage: &mut FloatTextSlice = &mut self.0;
        let mut written = {
            let mut rest: &mut [u8] = storage;
            if write!(rest, "{value}").is_err() {
                0_usize
            } else {
                FLOAT_TEXT_CAPACITY.saturating_sub(rest.len())
            }
        };
        let Some(spelling) = storage.get(..written) else {
            return NameText::from(EMPTY_STR);
        };
        let needs_suffix = value.is_finite()
            && !spelling
                .iter()
                .any(|byte| matches!(byte, b'.' | b'e' | b'E'));
        if needs_suffix && let Some(tail) = storage.get_mut(written..) {
            let mut rest = tail;
            if rest.write_all(FLOAT_SUFFIX).is_ok() {
                written = FLOAT_TEXT_CAPACITY.saturating_sub(rest.len());
            }
        }
        match storage.get(..written).map(std::str::from_utf8) {
            Some(Ok(text)) => NameText::from(text),
            Some(Err(_)) | None => NameText::from(EMPTY_STR),
        }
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
    let mut buffer = FloatBuffer::empty();
    let storage: &mut FloatTextSlice = &mut buffer.0;
    let printed_len = {
        let mut rest: &mut [u8] = storage;
        if write!(rest, "{value:.0$e}", significant - 1_usize).is_err() {
            return Flag::Lowered;
        }
        FLOAT_TEXT_CAPACITY.saturating_sub(rest.len())
    };
    let Some(formatted) = storage.get(..printed_len) else {
        return Flag::Lowered;
    };
    let printed = formatted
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

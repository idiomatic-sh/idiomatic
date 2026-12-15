//! Stateless service implementing decoded property reads and binary64 formatting/exactness.
use super::constants::{
    BINARY_DIGIT_BITS, EXPONENT_BIAS, EXPONENT_MASK, FLOAT_SUFFIX, FLOAT_TEXT_CAPACITY,
    HEX_DIGIT_BITS, MANTISSA_BITS, MANTISSA_MASK, OCTAL_DIGIT_BITS, PRINTED_DIGITS_LIMIT,
};
use super::interface::Decoded;
use super::types::{DecodedText, FloatBits, FloatBuffer};
use crate::author::concepts::element_reads::types::{ElementPropertyKey, Elements};
use crate::author::types::ByteSlice;
use instrumentation::{Instruments, PointName};
use ryo_relations::cells::types::Flag;
use ryo_table::table::types::{NameText, Position};
use ryo_tree::tree_read::types::PropertyId;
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

impl FloatBuffer {
    /// Borrows the underlying stack byte slice mutably inside the concept.
    #[inline]
    pub(super) const fn as_mut_slice(&mut self) -> &mut FloatTextSlice {
        &mut self.0
    }
}

/// Stateless unit service for `Decoded` operations.
#[derive(Clone, Copy, Debug, Default)]
pub struct DecodedService;

/// Format binary64 values on the worker which requested the literal rows.
#[derive(Debug)]
pub struct Binary64Writer<I> {
    /// Retained by the selected provider worker.
    instruments: I,
}
impl<I> Binary64Writer<I> {
    /// Bind the worker recorder before the first request.
    #[must_use = "bind the worker to the binary64 writer"]
    pub const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> Decoded for Binary64Writer<I> {
    fn decoded_at<'e>(&self, elements: &'e Elements, at: Position) -> DecodedText<'e> {
        DecodedService.decoded_at(elements, at)
    }

    fn exact_digits(&self, written: NameText<'_>, bits: FloatBits) -> Flag {
        DecodedService.exact_digits(written, bits)
    }

    fn property_at<'e>(
        &self,
        elements: &'e Elements,
        at: Position,
        property: PropertyId,
    ) -> DecodedText<'e> {
        DecodedService.property_at(elements, at, property)
    }

    /// Write the canonical spelling into the caller's scratch buffer.
    fn binary64_text<'b>(&self, bits: FloatBits, buffer: &'b mut FloatBuffer) -> NameText<'b> {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(Binary64Writer.binary64_text)
            )),
            || DecodedService.binary64_text(bits, buffer),
        )
    }
}

impl Decoded for DecodedService {
    fn binary64_text<'b>(&self, bits: FloatBits, buffer: &'b mut FloatBuffer) -> NameText<'b> {
        let value = f64::from_bits(u64::from(bits));
        let storage = buffer.as_mut_slice();
        let mut written = {
            let mut rest: &mut [u8] = storage;
            if write!(rest, "{value}").is_err() {
                0_usize
            } else {
                FLOAT_TEXT_CAPACITY.saturating_sub(rest.len())
            }
        };
        let needs_suffix = value.is_finite()
            && !storage
                .get(..written)
                .unwrap_or_default()
                .iter()
                .any(|byte| matches!(byte, b'.' | b'e' | b'E'));
        if needs_suffix && let Some(tail) = storage.get_mut(written..) {
            let mut rest = tail;
            if rest.write_all(FLOAT_SUFFIX).is_ok() {
                written = FLOAT_TEXT_CAPACITY.saturating_sub(rest.len());
            }
        }
        let text = storage
            .get(..written)
            .map_or_else(Default::default, |slice| {
                std::str::from_utf8(slice).unwrap_or_default()
            });
        NameText::from(text)
    }

    fn decoded_at<'e>(&self, elements: &'e Elements, at: Position) -> DecodedText<'e> {
        self.property_at(elements, at, PropertyId::default())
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
        let table = &elements.inner().engine;
        let properties = &table.decoded;
        let text = <&[u8]>::from(table.decoded_text.as_slice());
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
        let from = usize::try_from(u32::from(entry.from)).unwrap_or(usize::MAX);
        let to = usize::try_from(u32::from(entry.to)).unwrap_or(usize::MAX);
        let Some(bytes) = text.get(from..to) else {
            return DecodedText::Unrecorded;
        };
        match std::str::from_utf8(bytes) {
            Ok(valid) => DecodedText::Text(NameText::from(valid)),
            Err(_) => DecodedText::NotUtf8,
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
    let mut buffer = FloatBuffer::default();
    let storage = buffer.as_mut_slice();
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
fn parse_prefix(bytes: ByteSlice<'_>) -> Option<PrefixedDigits<'_>> {
    match <&[u8]>::from(bytes) {
        [b'0', b'x', digits @ ..] => Some(PrefixedDigits {
            width: DigitBitWidth(HEX_DIGIT_BITS),
            digits: ByteSlice::from(digits),
        }),
        [b'0', b'o', digits @ ..] => Some(PrefixedDigits {
            width: DigitBitWidth(OCTAL_DIGIT_BITS),
            digits: ByteSlice::from(digits),
        }),
        [b'0', b'b', digits @ ..] => Some(PrefixedDigits {
            width: DigitBitWidth(BINARY_DIGIT_BITS),
            digits: ByteSlice::from(digits),
        }),
        _ => None,
    }
}

/// Checks whether a `0x`, `0o`, or `0b` integer spelling equals `bits` without rounding.
fn prefixed_exact(written: NameText<'_>, bits: FloatBits) -> Flag {
    let value = f64::from_bits(u64::from(bits)).abs();
    let Some(prefixed) = parse_prefix(ByteSlice::from(<&str>::from(written).as_bytes())) else {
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
        for shift in (0_u32..count).rev() {
            let wanted = significant_bits
                .checked_sub(bit_index + 1_u32)
                .map_or(0_u64, |below| (significant >> below) & 1_u64);
            if u64::from((digit >> shift) & 1_u32) != wanted {
                return Flag::Lowered;
            }
            bit_index += 1_u32;
        }
    }
    Flag::Raised
}

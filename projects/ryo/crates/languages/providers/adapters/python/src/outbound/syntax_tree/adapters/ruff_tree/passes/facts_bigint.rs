//! Bounded exact arbitrary-precision signed integer core types, parsing, float conversion,
//! and canonical formatting matching `CPython` semantics.
//!
//! Uses a bounded-heap `Vec<Limb>` magnitude representation supporting up to [`MAX_ARITH_BITS`]
//! (`1 MiB` bits = `16,384` limbs) for linear-time operations (`+`, `-`, shifts, bitwise, power-of-2
//! exponentiation, and bare literals) and up to [`MAX_QUADRATIC_LIMBS`] (`65,536` bits) for general
//! quadratic multiplication and division. Exceeding either bound returns an explicit
//! [`BigIntError::LimitExceeded`] distinct from syntax or runtime domain errors.

use super::super::constants::{
    BIN_LOWER, BIN_UPPER, CONST_INT_PREFIX, HEX_LOWER, HEX_UPPER, OCT_LOWER, OCT_UPPER,
    ZERO_DECIMAL,
};
use super::super::types::TextScratch;
use core::cmp::Ordering;
use core::fmt::Write as _;
use ruff_python_ast::Int;
use ryo_language::Flag;

/// Maximum base-`2^64` limbs permitted for linear-time arithmetic and bare literals (`1 MiB` bits).
pub(super) const MAX_ARITH_LIMBS: usize = 16_384_usize;

/// Maximum bit width corresponding to [`MAX_ARITH_LIMBS`] (`1_048_576` bits).
pub(super) const MAX_ARITH_BITS: u32 = 1_048_576_u32;

/// Maximum base-`2^64` limbs permitted for quadratic schoolbook multiplication/division (`65,536` bits).
pub(super) const MAX_QUADRATIC_LIMBS: usize = 1_024_usize;

/// Maximum bit width corresponding to [`MAX_QUADRATIC_LIMBS`] (`65,536` bits).
pub(super) const MAX_QUADRATIC_BITS: u32 = 65_536_u32;

/// Maximum significant decimal digits accepted for bare decimal integer literals (above `CPython`'s `4300`).
const MAX_DEC_LITERAL_DIGITS: usize = 10_000_usize;

/// Maximum bit position permitted for bare power-of-two (`0x`/`0o`/`0b`) integer literals (`1 MiB` bits).
const MAX_LITERAL_BITS: usize = 1_048_576_usize;

/// Base `10^9` used when converting a [`BigInt`] magnitude into decimal digits.
const DEC_BASE: u64 = 1_000_000_000_u64;

/// Base `10^9` as `u128` for `u64`-limb decimal division without casts.
const DEC_BASE_128: u128 = 1_000_000_000_u128;

/// Base-`2^64` little-endian unsigned magnitude limb.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub(super) struct Limb(pub(super) u64);

/// 128-bit intermediate limb product or sum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct WideWord(pub(super) u128);

/// Bit length, bit index, or shift amount within a [`BigInt`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub(super) struct BitCount(pub(super) u32);

/// Limb count, limb index, or limb capacity bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub(super) struct LimbCount(pub(super) usize);

/// IEEE-754 binary64 floating-point value.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(transparent)]
pub(super) struct FloatVal(pub(super) f64);

/// Biased 11-bit IEEE-754 binary64 exponent field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct FloatExpBits(pub(super) u64);

/// 52-bit IEEE-754 binary64 significand field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct FloatMantissa(pub(super) u64);

/// Borrowed raw Python integer literal text (`0x`/`0o`/`0b`/base-10 with optional `_`).
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
pub(super) struct LiteralDigits<'a>(pub(super) &'a str);

/// Owned canonical unsigned base-10 digit string with no leading zeros.
#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct DecimalDigits(pub(super) String);

/// Base-`10^9` decimal digit chunk produced during decimal conversion.
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
struct DecChunk(u32);

/// Base-10 chunk multiplier or addend (`<= 10^9`).
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
struct DecFactor(u64);

/// Integer literal radix (`2`, `8`, `10`, or `16`).
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
struct Radix(u32);

/// Single ASCII byte from a Python integer literal token.
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
struct AsciiDigit(u8);

/// Structured error produced by [`BigInt`] parsing or arithmetic operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BigIntError {
    /// Input literal token did not contain valid digits in the declared radix.
    InvalidLiteral,
    /// Operation raises a Python runtime domain error (`ZeroDivisionError`, negative shift, `0 ** -1`).
    DomainError,
    /// Exact integer value overflows IEEE-754 `f64` (`OverflowError` in Python).
    FloatOverflow,
    /// Result or intermediate exceeds bounded arbitrary-precision memory/work limits.
    LimitExceeded,
}

/// Sign of a [`BigInt`] (`NonNegative` for `>= 0`, `Negative` for `< 0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum IntSign {
    /// Zero or positive value.
    NonNegative,
    /// Strictly negative value.
    Negative,
}

/// Classification of an IEEE-754 `f64` against Python's exact integer domain.
pub(super) enum ExactFloatInt {
    /// Finite `f64` equal to an exact mathematical integer.
    Int(BigInt),
    /// Finite non-integral `f64` or `+/-inf`.
    NonInt(FloatVal),
    /// IEEE-754 `NaN` (not equal to any value, including itself).
    Nan,
}

/// Outcome of raising a [`BigInt`] to a [`BigInt`] exponent under `CPython` rules.
pub(super) enum IntPowValue {
    /// Non-negative exponent yielding an exact [`BigInt`].
    Int(BigInt),
    /// Negative exponent yielding an IEEE-754 `f64`.
    Float(FloatVal),
}

/// Bitwise operation kind over infinite two's-complement Python integers.
#[derive(Clone, Copy)]
pub(super) enum BitOp {
    /// Bitwise AND (`&`).
    And,
    /// Bitwise OR (`|`).
    Or,
    /// Bitwise XOR (`^`).
    Xor,
}

/// Bounded exact signed arbitrary-precision integer with little-endian [`Limb`] storage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct BigInt {
    /// Value sign (`NonNegative` whenever `limbs` is empty).
    pub(super) sign: IntSign,
    /// Little-endian base-`2^64` magnitude limbs with no trailing zeros.
    pub(super) limbs: Vec<Limb>,
}

/// Extract the low 64 bits of `val` without integer `as` casts.
#[inline]
pub(super) const fn low_u64(val: WideWord) -> Limb {
    let [b0, b1, b2, b3, b4, b5, b6, b7, ..] = val.0.to_le_bytes();
    Limb(u64::from_le_bytes([b0, b1, b2, b3, b4, b5, b6, b7]))
}

/// Extract the high 64 bits of `val` without integer `as` casts.
#[inline]
pub(super) const fn high_u64(val: WideWord) -> Limb {
    let [_, _, _, _, _, _, _, _, b8, b9, b10, b11, b12, b13, b14, b15] = val.0.to_le_bytes();
    Limb(u64::from_le_bytes([b8, b9, b10, b11, b12, b13, b14, b15]))
}

/// Extract the low 32 bits of `val` without integer `as` casts.
#[inline]
const fn low_u32(val: Limb) -> DecChunk {
    let [b0, b1, b2, b3, ..] = val.0.to_le_bytes();
    DecChunk(u32::from_le_bytes([b0, b1, b2, b3]))
}

/// Remove trailing zero limbs, returning the normalized vector.
pub(super) fn trimmed_limbs(mut limbs: Vec<Limb>) -> Vec<Limb> {
    while limbs.last() == Some(&Limb(0_u64)) {
        let popped = limbs.pop();
        debug_assert_eq!(popped, Some(Limb(0_u64)), "trailing zero limb popped");
    }
    limbs
}

/// Bit length of a normalized little-endian magnitude (`0` for empty).
pub(super) fn mag_bit_len(limbs: &[Limb]) -> BitCount {
    let Some(&top) = limbs.last() else {
        return BitCount(0_u32);
    };
    let full = match u32::try_from(limbs.len().saturating_sub(1_usize)) {
        Ok(words) => words.saturating_mul(64_u32),
        Err(_) => u32::MAX,
    };
    BitCount(full.saturating_add(64_u32 - top.0.leading_zeros()))
}

/// Read bit `bit_idx` (`0` = LSB) of a normalized little-endian magnitude.
pub(super) fn mag_bit(limbs: &[Limb], bit_idx: BitCount) -> Limb {
    let Ok(limb_idx) = usize::try_from(bit_idx.0 >> 6_u32) else {
        return Limb(0_u64);
    };
    let bit_off = bit_idx.0 & 63_u32;
    let limb = match limbs.get(limb_idx) {
        Some(&val) => val.0,
        None => 0_u64,
    };
    Limb((limb >> bit_off) & 1_u64)
}

/// Check whether any bit strictly below `bit_count` is set in `limbs`.
fn mag_any_low_bit(limbs: &[Limb], bit_count: BitCount) -> Flag {
    let full_limbs = match usize::try_from(bit_count.0 >> 6_u32) {
        Ok(count) => count,
        Err(_) => limbs.len(),
    };
    let rem_bits = bit_count.0 & 63_u32;
    for &limb in limbs.iter().take(full_limbs) {
        if limb.0 != 0_u64 {
            return Flag::Raised;
        }
    }
    if rem_bits > 0_u32
        && let Some(&limb) = limbs.get(full_limbs)
        && (limb.0 & ((1_u64 << rem_bits) - 1_u64)) != 0_u64
    {
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Extract a 64-bit window starting at bit offset `shift` from `limbs`.
pub(super) fn mag_bits_from(limbs: &[Limb], shift: BitCount) -> Limb {
    let Ok(base) = usize::try_from(shift.0 >> 6_u32) else {
        return Limb(0_u64);
    };
    let off = shift.0 & 63_u32;
    let w0 = match limbs.get(base) {
        Some(&val) => val.0,
        None => 0_u64,
    };
    if off == 0_u32 {
        return Limb(w0);
    }
    let w1 = match limbs.get(base.saturating_add(1_usize)) {
        Some(&val) => val.0,
        None => 0_u64,
    };
    Limb((w0 >> off) | (w1 << (64_u32 - off)))
}

/// Shift an unsigned magnitude left by `shift` bits, enforcing `max_limbs`.
pub(super) fn shl_mag(
    limbs: &[Limb],
    shift: BitCount,
    max_limbs: LimbCount,
) -> Result<Vec<Limb>, BigIntError> {
    if limbs.is_empty() || shift.0 == 0_u32 {
        return Ok(limbs.to_vec());
    }
    let Ok(word_shift) = usize::try_from(shift.0 >> 6_u32) else {
        return Err(BigIntError::LimitExceeded);
    };
    let bit_shift = shift.0 & 63_u32;
    let new_len = limbs
        .len()
        .saturating_add(word_shift)
        .saturating_add(usize::from(bit_shift > 0_u32));
    if new_len > max_limbs.0.saturating_add(1_usize) {
        return Err(BigIntError::LimitExceeded);
    }
    let mut out = vec![Limb(0_u64); new_len];
    if bit_shift == 0_u32 {
        for (idx, &limb) in limbs.iter().enumerate() {
            if let Some(dest) = out.get_mut(idx + word_shift) {
                *dest = limb;
            }
        }
    } else {
        let mut carry = 0_u64;
        for (idx, &limb) in limbs.iter().enumerate() {
            if let Some(dest) = out.get_mut(idx + word_shift) {
                *dest = Limb((limb.0 << bit_shift) | carry);
            }
            carry = limb.0 >> (64_u32 - bit_shift);
        }
        if let Some(dest) = out.get_mut(limbs.len() + word_shift) {
            *dest = Limb(carry);
        }
    }
    let out = trimmed_limbs(out);
    if out.len() > max_limbs.0 {
        return Err(BigIntError::LimitExceeded);
    }
    Ok(out)
}

/// Read limb `idx` from `limbs`, returning zero when out of bounds.
#[inline]
pub(super) fn limb_at(limbs: &[Limb], idx: LimbCount) -> Limb {
    match limbs.get(idx.0) {
        Some(&val) => val,
        None => Limb(0_u64),
    }
}

/// Compare two normalized little-endian magnitudes.
pub(super) fn cmp_mag(lhs: &[Limb], rhs: &[Limb]) -> Ordering {
    lhs.len()
        .cmp(&rhs.len())
        .then_with(|| lhs.iter().rev().cmp(rhs.iter().rev()))
}

/// Shift an unsigned magnitude right by `shift` bits.
pub(super) fn shr_mag(limbs: &[Limb], shift: BitCount) -> Vec<Limb> {
    if limbs.is_empty() || shift.0 == 0_u32 {
        return limbs.to_vec();
    }
    let Ok(word_shift) = usize::try_from(shift.0 >> 6_u32) else {
        return Vec::new();
    };
    if word_shift >= limbs.len() {
        return Vec::new();
    }
    let bit_shift = shift.0 & 63_u32;
    let mut out = Vec::with_capacity(limbs.len() - word_shift);
    if bit_shift == 0_u32 {
        if let Some(tail) = limbs.get(word_shift..) {
            out.extend_from_slice(tail);
        }
    } else {
        for idx in word_shift..limbs.len() {
            let lo = limb_at(limbs, LimbCount(idx)).0 >> bit_shift;
            let hi = limb_at(limbs, LimbCount(idx + 1_usize)).0 << (64_u32 - bit_shift);
            out.push(Limb(lo | hi));
        }
    }
    trimmed_limbs(out)
}

/// Convert a magnitude with `<= 2` limbs into [`WideWord`].
pub(super) fn mag_to_u128(limbs: &[Limb]) -> WideWord {
    let lo = u128::from(limb_at(limbs, LimbCount(0_usize)).0);
    let hi = u128::from(limb_at(limbs, LimbCount(1_usize)).0);
    WideWord(lo | (hi << 64_u32))
}

/// Convert a [`WideWord`] into normalized little-endian [`Limb`] storage.
pub(super) fn u128_to_mag(val: WideWord) -> Vec<Limb> {
    if val.0 == 0_u128 {
        return Vec::new();
    }
    let lo = low_u64(val);
    let hi = high_u64(val);
    if hi.0 == 0_u64 {
        vec![lo]
    } else {
        vec![lo, hi]
    }
}

/// Assemble an IEEE-754 `f64` from `(sign, exp_bits, mantissa)` with zero `as` casts.
pub(super) fn make_f64(sign: IntSign, exp_bits: FloatExpBits, mantissa: FloatMantissa) -> FloatVal {
    let sign_bit = match sign {
        IntSign::Negative => 1_u64 << 63_u32,
        IntSign::NonNegative => 0_u64,
    };
    FloatVal(f64::from_bits(
        sign_bit | (exp_bits.0 << 52_u32) | mantissa.0,
    ))
}

/// Mutable little-endian base-`2^64` unsigned magnitude accumulator.
struct MagAccum {
    /// Little-endian limbs.
    limbs: Vec<Limb>,
}

impl MagAccum {
    /// Allocate an empty accumulator with initial limb capacity.
    fn with_capacity(capacity: LimbCount) -> Self {
        Self {
            limbs: Vec::with_capacity(capacity.0),
        }
    }

    /// Copy an existing normalized limb slice into a mutable accumulator.
    fn from_slice(limbs: &[Limb]) -> Self {
        let mut copy = Vec::with_capacity(limbs.len());
        copy.extend_from_slice(limbs);
        Self { limbs: copy }
    }

    /// Divide a normalized magnitude in place by [`DEC_BASE`] (`10^9`), returning the remainder.
    fn div_mod_dec_base(&mut self) -> DecChunk {
        let mut rem = 0_u128;
        for slot in self.limbs.iter_mut().rev() {
            let cur = (rem << 64_u32) | u128::from(slot.0);
            *slot = low_u64(WideWord(cur / DEC_BASE_128));
            rem = cur % DEC_BASE_128;
        }
        if self.limbs.last() == Some(&Limb(0_u64)) {
            let popped = self.limbs.pop();
            debug_assert_eq!(popped, Some(Limb(0_u64)), "trailing zero limb popped");
        }
        low_u32(low_u64(WideWord(rem)))
    }

    /// Multiply in place by `factor <= 10^9` and add `addend < factor`.
    fn mul_add_chunk(&mut self, factor: DecFactor, addend: DecFactor) {
        let factor_128 = u128::from(factor.0);
        let mut carry = u128::from(addend.0);
        for slot in &mut self.limbs {
            let prod = u128::from(slot.0) * factor_128 + carry;
            *slot = low_u64(WideWord(prod));
            carry = u128::from(high_u64(WideWord(prod)).0);
        }
        if carry > 0_u128 {
            self.limbs.push(low_u64(WideWord(carry)));
        }
    }

    /// Trim trailing zero limbs and convert into a normalized [`BigInt`].
    fn into_bigint(mut self, sign: IntSign) -> BigInt {
        while self.limbs.last() == Some(&Limb(0_u64)) {
            let popped = self.limbs.pop();
            debug_assert_eq!(popped, Some(Limb(0_u64)), "trailing zero limb popped");
        }
        BigInt::from_parts(sign, self.limbs)
    }
}

/// Convert an ASCII digit in `radix` (`2`, `8`, `10`, `16`) into its numeric value.
fn parse_digit(byte: AsciiDigit, radix: Radix) -> Result<Limb, BigIntError> {
    let val = match byte.0 {
        b'0'..=b'9' => u32::from(byte.0 - b'0'),
        b'a'..=b'f' => u32::from(byte.0 - b'a') + 10_u32,
        b'A'..=b'F' => u32::from(byte.0 - b'A') + 10_u32,
        _ => return Err(BigIntError::InvalidLiteral),
    };
    if val >= radix.0 {
        return Err(BigIntError::InvalidLiteral);
    }
    Ok(Limb(u64::from(val)))
}

/// Parse an unsigned base-`2^bits_per_digit` (`0b`, `0o`, `0x`) integer literal in O(L) linear time.
fn parse_pow2_literal(
    body: LiteralDigits<'_>,
    bits_per_digit: BitCount,
) -> Result<BigInt, BigIntError> {
    let radix = Radix(1_u32 << bits_per_digit.0);
    let Ok(step) = usize::try_from(bits_per_digit.0) else {
        return Err(BigIntError::InvalidLiteral);
    };
    let est_limbs = (body.0.len().saturating_mul(step) >> 6_usize)
        .min(MAX_LITERAL_BITS >> 6_usize)
        .saturating_add(2_usize);
    let mut limbs = vec![Limb(0_u64); est_limbs];
    let mut bit_pos = 0_usize;
    let mut saw_digit = Flag::Lowered;
    for &byte in body.0.as_bytes().iter().rev() {
        if byte == b'_' {
            continue;
        }
        let digit = parse_digit(AsciiDigit(byte), radix)?;
        saw_digit = Flag::Raised;
        if digit.0 != 0_u64 {
            if bit_pos >= MAX_LITERAL_BITS {
                return Err(BigIntError::LimitExceeded);
            }
            let word = bit_pos >> 6_usize;
            let Ok(off) = u32::try_from(bit_pos & 63_usize) else {
                return Err(BigIntError::LimitExceeded);
            };
            let shifted = WideWord(u128::from(digit.0) << off);
            let lo = low_u64(shifted);
            let hi = high_u64(shifted);
            if let Some(slot) = limbs.get_mut(word) {
                slot.0 |= lo.0;
            }
            if hi.0 != 0_u64
                && let Some(slot) = limbs.get_mut(word.saturating_add(1_usize))
            {
                slot.0 |= hi.0;
            }
        }
        bit_pos = bit_pos.saturating_add(step);
    }
    if saw_digit == Flag::Lowered {
        return Err(BigIntError::InvalidLiteral);
    }
    let limbs = trimmed_limbs(limbs);
    if limbs.len() > MAX_ARITH_LIMBS {
        return Err(BigIntError::LimitExceeded);
    }
    Ok(BigInt::from_parts(IntSign::NonNegative, limbs))
}

/// Parse an unsigned base-10 integer literal in 9-digit chunks up to [`MAX_DEC_LITERAL_DIGITS`].
fn parse_decimal_literal(body: LiteralDigits<'_>) -> Result<BigInt, BigIntError> {
    let mut accum = MagAccum::with_capacity(LimbCount((body.0.len() / 18_usize).saturating_add(2)));
    let mut saw_digit = Flag::Lowered;
    let mut saw_nonzero = Flag::Lowered;
    let mut sig_digits = 0_usize;
    let mut chunk_val = 0_u64;
    let mut chunk_mul = 1_u64;
    for &byte in body.0.as_bytes() {
        if byte == b'_' {
            continue;
        }
        let digit = parse_digit(AsciiDigit(byte), Radix(10_u32))?;
        saw_digit = Flag::Raised;
        if saw_nonzero == Flag::Lowered {
            if digit.0 == 0_u64 {
                continue;
            }
            saw_nonzero = Flag::Raised;
        }
        sig_digits = sig_digits.saturating_add(1_usize);
        if sig_digits > MAX_DEC_LITERAL_DIGITS {
            return Err(BigIntError::LimitExceeded);
        }
        chunk_val = chunk_val * 10_u64 + digit.0;
        chunk_mul *= 10_u64;
        if chunk_mul == DEC_BASE {
            accum.mul_add_chunk(DecFactor(chunk_mul), DecFactor(chunk_val));
            chunk_val = 0_u64;
            chunk_mul = 1_u64;
        }
    }
    if saw_digit == Flag::Lowered {
        return Err(BigIntError::InvalidLiteral);
    }
    if chunk_mul > 1_u64 {
        accum.mul_add_chunk(DecFactor(chunk_mul), DecFactor(chunk_val));
    }
    Ok(accum.into_bigint(IntSign::NonNegative))
}

/// Parse a Ruff integer literal (small `u64` or arbitrary-radix underscored big integer).
pub(super) fn parse_ruff_int(int: &Int) -> Result<BigInt, BigIntError> {
    if let Some(val) = int.as_u64() {
        return Ok(BigInt::from_limb(Limb(val)));
    }
    let raw = int.to_string();
    parse_python_literal(LiteralDigits(&raw))
}

/// Parse an unsigned Python integer literal token (`0x`, `0o`, `0b`, or base-10 with `_`).
pub(super) fn parse_python_literal(raw: LiteralDigits<'_>) -> Result<BigInt, BigIntError> {
    if let Some(rest) = raw
        .0
        .strip_prefix(HEX_LOWER)
        .or_else(|| raw.0.strip_prefix(HEX_UPPER))
    {
        return parse_pow2_literal(LiteralDigits(rest), BitCount(4_u32));
    }
    if let Some(rest) = raw
        .0
        .strip_prefix(OCT_LOWER)
        .or_else(|| raw.0.strip_prefix(OCT_UPPER))
    {
        return parse_pow2_literal(LiteralDigits(rest), BitCount(3_u32));
    }
    if let Some(rest) = raw
        .0
        .strip_prefix(BIN_LOWER)
        .or_else(|| raw.0.strip_prefix(BIN_UPPER))
    {
        return parse_pow2_literal(LiteralDigits(rest), BitCount(1_u32));
    }
    parse_decimal_literal(raw)
}

impl BigInt {
    /// Construct integer zero.
    pub(super) const fn zero() -> Self {
        Self {
            sign: IntSign::NonNegative,
            limbs: Vec::new(),
        }
    }

    /// Construct from sign and already-trimmed limbs, normalizing zero to `NonNegative`.
    pub(super) const fn from_parts(sign: IntSign, limbs: Vec<Limb>) -> Self {
        if limbs.is_empty() {
            Self {
                sign: IntSign::NonNegative,
                limbs,
            }
        } else {
            Self { sign, limbs }
        }
    }

    /// Construct a non-negative [`BigInt`] from a single [`Limb`].
    pub(super) fn from_limb(val: Limb) -> Self {
        if val.0 == 0_u64 {
            return Self::zero();
        }
        Self {
            sign: IntSign::NonNegative,
            limbs: vec![val],
        }
    }

    /// Classify an IEEE-754 `f64`, extracting an exact [`BigInt`] whenever it has no fractional part.
    pub(super) fn from_exact_f64(val: FloatVal) -> ExactFloatInt {
        if val.0.is_nan() {
            return ExactFloatInt::Nan;
        }
        if !val.0.is_finite() {
            return ExactFloatInt::NonInt(val);
        }
        let bits = val.0.to_bits();
        let sign = if (bits >> 63_u32) != 0_u64 {
            IntSign::Negative
        } else {
            IntSign::NonNegative
        };
        let exp_bits = (bits >> 52_u32) & 0x7ff_u64;
        let mantissa = bits & 0x000f_ffff_ffff_ffff_u64;
        if exp_bits == 0_u64 && mantissa == 0_u64 {
            return ExactFloatInt::Int(Self::zero());
        }
        if exp_bits < 1023_u64 {
            return ExactFloatInt::NonInt(val);
        }
        let Ok(exp) = u32::try_from(exp_bits - 1023_u64) else {
            return ExactFloatInt::NonInt(val);
        };
        let sig = (1_u64 << 52_u32) | mantissa;
        if exp < 52_u32 {
            let frac_shift = 52_u32 - exp;
            if (sig & ((1_u64 << frac_shift) - 1_u64)) != 0_u64 {
                return ExactFloatInt::NonInt(val);
            }
            let mut out = Self::from_limb(Limb(sig >> frac_shift));
            out.sign = if out.is_zero() == Flag::Raised {
                IntSign::NonNegative
            } else {
                sign
            };
            return ExactFloatInt::Int(out);
        }
        let shift = BitCount(exp - 52_u32);
        let base = Self::from_limb(Limb(sig));
        match shl_mag(&base.limbs, shift, LimbCount(MAX_ARITH_LIMBS)) {
            Ok(limbs) => ExactFloatInt::Int(Self::from_parts(sign, limbs)),
            Err(_) => ExactFloatInt::NonInt(val),
        }
    }

    /// Report whether this integer equals zero.
    #[inline]
    pub(super) fn is_zero(&self) -> Flag {
        if self.limbs.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Return the small `u32` bit-count/exponent value if `0 <= self <= u32::MAX`.
    pub(super) fn as_bit_count(&self) -> Result<BitCount, BigIntError> {
        if self.sign == IntSign::Negative {
            return Err(BigIntError::DomainError);
        }
        match self.limbs.as_slice() {
            [] => Ok(BitCount(0_u32)),
            [only] => match u32::try_from(only.0) {
                Ok(val) => Ok(BitCount(val)),
                Err(err) => {
                    debug_assert!(!err.to_string().is_empty(), "u32 overflow diagnostic");
                    Err(BigIntError::LimitExceeded)
                }
            },
            _ => Err(BigIntError::LimitExceeded),
        }
    }

    /// Convert to IEEE-754 `f64` using exact round-to-nearest-even (`CPython` `PyLong_AsDouble`).
    pub(super) fn to_f64(&self) -> Result<FloatVal, BigIntError> {
        let bits = mag_bit_len(&self.limbs).0;
        if bits == 0_u32 {
            return Ok(FloatVal(0.0_f64));
        }
        let mut exp = bits - 1_u32;
        if exp > 1024_u32 {
            return Err(BigIntError::FloatOverflow);
        }
        let mut sig53 = if bits <= 53_u32 {
            let low = mag_bits_from(&self.limbs, BitCount(0_u32)).0;
            low << (53_u32 - bits)
        } else {
            let shift = bits - 53_u32;
            let top53 = mag_bits_from(&self.limbs, BitCount(shift)).0 & ((1_u64 << 53_u32) - 1_u64);
            let round_bit = mag_bit(&self.limbs, BitCount(shift - 1_u32)).0;
            let sticky = mag_any_low_bit(&self.limbs, BitCount(shift - 1_u32)) == Flag::Raised;
            if round_bit == 1_u64 && (sticky || (top53 & 1_u64) == 1_u64) {
                top53 + 1_u64
            } else {
                top53
            }
        };
        if sig53 == (1_u64 << 53_u32) {
            sig53 >>= 1_u32;
            exp += 1_u32;
        }
        if exp > 1023_u32 {
            return Err(BigIntError::FloatOverflow);
        }
        let exp_bits = FloatExpBits(u64::from(exp) + 1023_u64);
        let mantissa = FloatMantissa(sig53 & ((1_u64 << 52_u32) - 1_u64));
        Ok(make_f64(self.sign, exp_bits, mantissa))
    }

    /// Format the unsigned magnitude as a canonical base-10 digit string with no leading zeros.
    pub(super) fn to_unsigned_decimal(&self) -> DecimalDigits {
        if self.limbs.is_empty() {
            return DecimalDigits(String::from(ZERO_DECIMAL));
        }
        let mut work = MagAccum::from_slice(&self.limbs);
        let mut chunks = Vec::with_capacity(self.limbs.len().saturating_mul(3_usize));
        while !work.limbs.is_empty() {
            chunks.push(work.div_mod_dec_base());
        }
        let mut out = String::with_capacity(chunks.len() * 9_usize);
        if let Some((&top, rest)) = chunks.split_last() {
            if let Err(err) = write!(out, "{}", top.0) {
                debug_assert!(!err.to_string().is_empty(), "String write never fails");
            }
            for &chunk in rest.iter().rev() {
                if let Err(err) = write!(out, "{:09}", chunk.0) {
                    debug_assert!(!err.to_string().is_empty(), "String write never fails");
                }
            }
        }
        DecimalDigits(out)
    }

    /// Append the canonical constant-key integer representation (`"I:0"`, `"I:-1"`, `"I:10000000000000000"`).
    pub(super) fn write_constant_key(&self, out: &mut TextScratch) {
        out.0.push_str(CONST_INT_PREFIX);
        let Some((&top, rest)) = self.limbs.split_last() else {
            out.0.push('0');
            return;
        };
        if self.sign == IntSign::Negative {
            out.0.push('-');
        }
        if let Err(err) = write!(out.0, "{:x}", top.0) {
            debug_assert!(!err.to_string().is_empty(), "String write never fails");
        }
        for &limb in rest.iter().rev() {
            if let Err(err) = write!(out.0, "{:016x}", limb.0) {
                debug_assert!(!err.to_string().is_empty(), "String write never fails");
            }
        }
    }
}

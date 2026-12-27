//! Bounded exact arbitrary-precision signed integer core types, parsing, float conversion,
//! and canonical formatting matching `CPython` semantics.
//!
//! Uses a bounded-heap `Vec<u64>` magnitude representation supporting up to [`MAX_ARITH_BITS`]
//! (`1 MiB` bits = `16,384` limbs) for linear-time operations (`+`, `-`, shifts, bitwise, power-of-2
//! exponentiation, and bare literals) and up to [`MAX_QUADRATIC_LIMBS`] (`65,536` bits) for general
//! quadratic multiplication and division. Exceeding either bound returns an explicit
//! [`BigIntError::LimitExceeded`] distinct from syntax or runtime domain errors.

mod ops;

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
    NonInt(f64),
    /// IEEE-754 `NaN` (not equal to any value, including itself).
    Nan,
}

/// Outcome of raising a [`BigInt`] to a [`BigInt`] exponent under `CPython` rules.
pub(super) enum IntPowValue {
    /// Non-negative exponent yielding an exact [`BigInt`].
    Int(BigInt),
    /// Negative exponent yielding an IEEE-754 `f64`.
    Float(f64),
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

/// Bounded exact signed arbitrary-precision integer with little-endian `u64` limbs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct BigInt {
    /// Value sign (`NonNegative` whenever `limbs` is empty).
    sign: IntSign,
    /// Little-endian base-`2^64` magnitude limbs with no trailing zeros.
    limbs: Vec<u64>,
}

/// Extract the low 64 bits of `val` without integer `as` casts.
#[inline]
pub(super) const fn low_u64(val: u128) -> u64 {
    let [b0, b1, b2, b3, b4, b5, b6, b7, ..] = val.to_le_bytes();
    u64::from_le_bytes([b0, b1, b2, b3, b4, b5, b6, b7])
}

/// Extract the high 64 bits of `val` without integer `as` casts.
#[inline]
pub(super) const fn high_u64(val: u128) -> u64 {
    let [_, _, _, _, _, _, _, _, b8, b9, b10, b11, b12, b13, b14, b15] = val.to_le_bytes();
    u64::from_le_bytes([b8, b9, b10, b11, b12, b13, b14, b15])
}

/// Extract the low 32 bits of `val` without integer `as` casts.
#[inline]
const fn low_u32(val: u64) -> u32 {
    let [b0, b1, b2, b3, ..] = val.to_le_bytes();
    u32::from_le_bytes([b0, b1, b2, b3])
}

/// Remove trailing zero limbs, returning the normalized vector.
pub(super) fn trimmed_limbs(mut limbs: Vec<u64>) -> Vec<u64> {
    while limbs.last() == Some(&0_u64) {
        let popped = limbs.pop();
        debug_assert_eq!(popped, Some(0_u64), "trailing zero limb popped");
    }
    limbs
}

/// Bit length of a normalized little-endian magnitude (`0` for empty).
pub(super) fn mag_bit_len(limbs: &[u64]) -> u32 {
    let Some(&top) = limbs.last() else {
        return 0_u32;
    };
    let full = u32::try_from(limbs.len().saturating_sub(1_usize))
        .unwrap_or(u32::MAX)
        .saturating_mul(64_u32);
    full.saturating_add(64_u32 - top.leading_zeros())
}

/// Read bit `bit_idx` (`0` = LSB) of a normalized little-endian magnitude.
pub(super) fn mag_bit(limbs: &[u64], bit_idx: u32) -> u64 {
    let limb_idx = usize::try_from(bit_idx >> 6_u32).unwrap_or(usize::MAX);
    let bit_off = bit_idx & 63_u32;
    let limb = match limbs.get(limb_idx) {
        Some(&val) => val,
        None => 0_u64,
    };
    (limb >> bit_off) & 1_u64
}

/// Check whether any bit strictly below `bit_count` is set in `limbs`.
fn mag_any_low_bit(limbs: &[u64], bit_count: u32) -> Flag {
    let full_limbs = usize::try_from(bit_count >> 6_u32).unwrap_or(usize::MAX);
    let rem_bits = bit_count & 63_u32;
    for &limb in limbs.iter().take(full_limbs) {
        if limb != 0_u64 {
            return Flag::Raised;
        }
    }
    if rem_bits > 0_u32
        && let Some(&limb) = limbs.get(full_limbs)
        && (limb & ((1_u64 << rem_bits) - 1_u64)) != 0_u64
    {
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Extract a 64-bit window starting at bit offset `shift` from `limbs`.
pub(super) fn mag_bits_from(limbs: &[u64], shift: u32) -> u64 {
    let base = usize::try_from(shift >> 6_u32).unwrap_or(usize::MAX);
    let off = shift & 63_u32;
    let w0 = match limbs.get(base) {
        Some(&val) => val,
        None => 0_u64,
    };
    if off == 0_u32 {
        return w0;
    }
    let w1 = match limbs.get(base.saturating_add(1_usize)) {
        Some(&val) => val,
        None => 0_u64,
    };
    (w0 >> off) | (w1 << (64_u32 - off))
}

/// Shift an unsigned magnitude left by `shift` bits, enforcing `max_limbs`.
pub(super) fn shl_mag(
    limbs: &[u64],
    shift: u32,
    max_limbs: usize,
) -> Result<Vec<u64>, BigIntError> {
    if limbs.is_empty() || shift == 0_u32 {
        return Ok(limbs.to_vec());
    }
    let word_shift = usize::try_from(shift >> 6_u32).unwrap_or(usize::MAX);
    let bit_shift = shift & 63_u32;
    let new_len = limbs
        .len()
        .saturating_add(word_shift)
        .saturating_add(usize::from(bit_shift > 0_u32));
    if new_len > max_limbs.saturating_add(1_usize) {
        return Err(BigIntError::LimitExceeded);
    }
    let mut out = vec![0_u64; new_len];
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
                *dest = (limb << bit_shift) | carry;
            }
            carry = limb >> (64_u32 - bit_shift);
        }
        if let Some(dest) = out.get_mut(limbs.len() + word_shift) {
            *dest = carry;
        }
    }
    let out = trimmed_limbs(out);
    if out.len() > max_limbs {
        return Err(BigIntError::LimitExceeded);
    }
    Ok(out)
}

/// Assemble an IEEE-754 `f64` from `(sign, exp_bits, mantissa)` with zero `as` casts.
pub(super) fn make_f64(sign: IntSign, exp_bits: u64, mantissa: u64) -> f64 {
    let sign_bit = match sign {
        IntSign::Negative => 1_u64 << 63_u32,
        IntSign::NonNegative => 0_u64,
    };
    f64::from_bits(sign_bit | (exp_bits << 52_u32) | mantissa)
}

/// Mutable little-endian base-`2^64` unsigned magnitude accumulator.
struct MagAccum {
    /// Little-endian limbs.
    limbs: Vec<u64>,
}

impl MagAccum {
    /// Allocate an empty accumulator with initial limb capacity.
    fn with_capacity(capacity: usize) -> Self {
        Self {
            limbs: Vec::with_capacity(capacity),
        }
    }

    /// Copy an existing normalized limb slice into a mutable accumulator.
    fn from_slice(limbs: &[u64]) -> Self {
        let mut copy = Vec::with_capacity(limbs.len());
        copy.extend_from_slice(limbs);
        Self { limbs: copy }
    }

    /// Divide a normalized magnitude in place by [`DEC_BASE`] (`10^9`), returning the remainder.
    fn div_mod_dec_base(&mut self) -> u32 {
        let mut rem = 0_u128;
        for slot in self.limbs.iter_mut().rev() {
            let cur = (rem << 64_u32) | u128::from(*slot);
            *slot = low_u64(cur / DEC_BASE_128);
            rem = cur % DEC_BASE_128;
        }
        if self.limbs.last() == Some(&0_u64) {
            let popped = self.limbs.pop();
            debug_assert_eq!(popped, Some(0_u64), "trailing zero limb popped");
        }
        low_u32(low_u64(rem))
    }

    /// Multiply in place by `factor <= 10^9` and add `addend < factor`.
    fn mul_add_chunk(&mut self, factor: u64, addend: u64) {
        let factor_128 = u128::from(factor);
        let mut carry = u128::from(addend);
        for slot in &mut self.limbs {
            let prod = u128::from(*slot) * factor_128 + carry;
            *slot = low_u64(prod);
            carry = u128::from(high_u64(prod));
        }
        if carry > 0_u128 {
            self.limbs.push(low_u64(carry));
        }
    }

    /// Trim trailing zero limbs and convert into a normalized [`BigInt`].
    fn into_bigint(mut self, sign: IntSign) -> BigInt {
        while self.limbs.last() == Some(&0_u64) {
            let popped = self.limbs.pop();
            debug_assert_eq!(popped, Some(0_u64), "trailing zero limb popped");
        }
        BigInt::from_parts(sign, self.limbs)
    }
}

/// Parse an unsigned base-`2^bits_per_digit` (`0b`, `0o`, `0x`) integer literal in O(L) linear time.
fn parse_pow2_literal(body: &str, bits_per_digit: u32) -> Result<BigInt, BigIntError> {
    let radix = 1_u32 << bits_per_digit;
    let step = usize::try_from(bits_per_digit).unwrap_or(4_usize);
    let est_limbs = (body.len().saturating_mul(step) >> 6_usize)
        .min(MAX_LITERAL_BITS >> 6_usize)
        .saturating_add(2_usize);
    let mut limbs = vec![0_u64; est_limbs];
    let mut bit_pos = 0_usize;
    let mut saw_digit = Flag::Lowered;
    for &byte in body.as_bytes().iter().rev() {
        if byte == b'_' {
            continue;
        }
        let digit = parse_digit(byte, radix)?;
        saw_digit = Flag::Raised;
        if digit != 0_u64 {
            if bit_pos >= MAX_LITERAL_BITS {
                return Err(BigIntError::LimitExceeded);
            }
            let word = bit_pos >> 6_usize;
            let off = u32::try_from(bit_pos & 63_usize).unwrap_or(0_u32);
            let shifted = u128::from(digit) << off;
            let lo = low_u64(shifted);
            let hi = high_u64(shifted);
            if let Some(slot) = limbs.get_mut(word) {
                *slot |= lo;
            }
            if hi != 0_u64
                && let Some(slot) = limbs.get_mut(word.saturating_add(1_usize))
            {
                *slot |= hi;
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
fn parse_decimal_literal(body: &str) -> Result<BigInt, BigIntError> {
    let mut accum = MagAccum::with_capacity((body.len() / 18_usize).saturating_add(2_usize));
    let mut saw_digit = Flag::Lowered;
    let mut saw_nonzero = Flag::Lowered;
    let mut sig_digits = 0_usize;
    let mut chunk_val = 0_u64;
    let mut chunk_mul = 1_u64;
    for &byte in body.as_bytes() {
        if byte == b'_' {
            continue;
        }
        let digit = parse_digit(byte, 10_u32)?;
        saw_digit = Flag::Raised;
        if saw_nonzero == Flag::Lowered {
            if digit == 0_u64 {
                continue;
            }
            saw_nonzero = Flag::Raised;
        }
        sig_digits = sig_digits.saturating_add(1_usize);
        if sig_digits > MAX_DEC_LITERAL_DIGITS {
            return Err(BigIntError::LimitExceeded);
        }
        chunk_val = chunk_val * 10_u64 + digit;
        chunk_mul *= 10_u64;
        if chunk_mul == DEC_BASE {
            accum.mul_add_chunk(chunk_mul, chunk_val);
            chunk_val = 0_u64;
            chunk_mul = 1_u64;
        }
    }
    if saw_digit == Flag::Lowered {
        return Err(BigIntError::InvalidLiteral);
    }
    if chunk_mul > 1_u64 {
        accum.mul_add_chunk(chunk_mul, chunk_val);
    }
    Ok(accum.into_bigint(IntSign::NonNegative))
}

/// Convert an ASCII digit in `radix` (`2`, `8`, `10`, `16`) into its numeric value.
fn parse_digit(byte: u8, radix: u32) -> Result<u64, BigIntError> {
    let val = match byte {
        b'0'..=b'9' => u32::from(byte - b'0'),
        b'a'..=b'f' => u32::from(byte - b'a') + 10_u32,
        b'A'..=b'F' => u32::from(byte - b'A') + 10_u32,
        _ => return Err(BigIntError::InvalidLiteral),
    };
    if val >= radix {
        return Err(BigIntError::InvalidLiteral);
    }
    Ok(u64::from(val))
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
    pub(super) const fn from_parts(sign: IntSign, limbs: Vec<u64>) -> Self {
        if limbs.is_empty() {
            Self {
                sign: IntSign::NonNegative,
                limbs,
            }
        } else {
            Self { sign, limbs }
        }
    }

    /// Construct a non-negative [`BigInt`] from `u64`.
    pub(super) fn from_u64(val: u64) -> Self {
        if val == 0_u64 {
            return Self::zero();
        }
        Self {
            sign: IntSign::NonNegative,
            limbs: vec![val],
        }
    }

    /// Parse a Ruff integer literal (small `u64` or arbitrary-radix underscored big integer).
    pub(super) fn from_ruff_int(int: &Int) -> Result<Self, BigIntError> {
        if let Some(val) = int.as_u64() {
            return Ok(Self::from_u64(val));
        }
        let raw = int.to_string();
        Self::parse_python_literal(&raw)
    }

    /// Parse an unsigned Python integer literal token (`0x`, `0o`, `0b`, or base-10 with `_`).
    pub(super) fn parse_python_literal(raw: &str) -> Result<Self, BigIntError> {
        if let Some(rest) = raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")) {
            return parse_pow2_literal(rest, 4_u32);
        }
        if let Some(rest) = raw.strip_prefix("0o").or_else(|| raw.strip_prefix("0O")) {
            return parse_pow2_literal(rest, 3_u32);
        }
        if let Some(rest) = raw.strip_prefix("0b").or_else(|| raw.strip_prefix("0B")) {
            return parse_pow2_literal(rest, 1_u32);
        }
        parse_decimal_literal(raw)
    }

    /// Classify an IEEE-754 `f64`, extracting an exact [`BigInt`] whenever it has no fractional part.
    pub(super) fn from_exact_f64(val: f64) -> ExactFloatInt {
        if val.is_nan() {
            return ExactFloatInt::Nan;
        }
        if !val.is_finite() {
            return ExactFloatInt::NonInt(val);
        }
        let bits = val.to_bits();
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
        let exp = u32::try_from(exp_bits - 1023_u64).unwrap_or(0_u32);
        let sig = (1_u64 << 52_u32) | mantissa;
        if exp < 52_u32 {
            let frac_shift = 52_u32 - exp;
            if (sig & ((1_u64 << frac_shift) - 1_u64)) != 0_u64 {
                return ExactFloatInt::NonInt(val);
            }
            let mut out = Self::from_u64(sig >> frac_shift);
            out.sign = if out.is_zero() == Flag::Raised {
                IntSign::NonNegative
            } else {
                sign
            };
            return ExactFloatInt::Int(out);
        }
        let shift = exp - 52_u32;
        let base = Self::from_u64(sig);
        match shl_mag(&base.limbs, shift, MAX_ARITH_LIMBS) {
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

    /// Return the small `u32` value if `0 <= self <= u32::MAX`.
    pub(super) fn as_u32(&self) -> Result<u32, BigIntError> {
        if self.sign == IntSign::Negative {
            return Err(BigIntError::DomainError);
        }
        match self.limbs.as_slice() {
            [] => Ok(0_u32),
            [only] => match u32::try_from(*only) {
                Ok(val) => Ok(val),
                Err(err) => {
                    debug_assert!(!err.to_string().is_empty(), "u32 overflow diagnostic");
                    Err(BigIntError::LimitExceeded)
                }
            },
            _ => Err(BigIntError::LimitExceeded),
        }
    }

    /// Convert to IEEE-754 `f64` using exact round-to-nearest-even (`CPython` `PyLong_AsDouble`).
    pub(super) fn to_f64(&self) -> Result<f64, BigIntError> {
        let bits = mag_bit_len(&self.limbs);
        if bits == 0_u32 {
            return Ok(0.0_f64);
        }
        let mut exp = bits - 1_u32;
        if exp > 1024_u32 {
            return Err(BigIntError::FloatOverflow);
        }
        let mut sig53 = if bits <= 53_u32 {
            let low = mag_bits_from(&self.limbs, 0_u32);
            low << (53_u32 - bits)
        } else {
            let shift = bits - 53_u32;
            let top53 = mag_bits_from(&self.limbs, shift) & ((1_u64 << 53_u32) - 1_u64);
            let round_bit = mag_bit(&self.limbs, shift - 1_u32);
            let sticky = mag_any_low_bit(&self.limbs, shift - 1_u32) == Flag::Raised;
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
        let exp_bits = u64::from(exp) + 1023_u64;
        let mantissa = sig53 & ((1_u64 << 52_u32) - 1_u64);
        Ok(make_f64(self.sign, exp_bits, mantissa))
    }

    /// Format the unsigned magnitude as a canonical base-10 digit string with no leading zeros.
    pub(super) fn to_unsigned_decimal(&self) -> String {
        if self.limbs.is_empty() {
            return String::from("0");
        }
        let mut work = MagAccum::from_slice(&self.limbs);
        let mut chunks = Vec::with_capacity(self.limbs.len().saturating_mul(3_usize));
        while !work.limbs.is_empty() {
            chunks.push(work.div_mod_dec_base());
        }
        let mut out = String::with_capacity(chunks.len() * 9_usize);
        if let Some((&top, rest)) = chunks.split_last() {
            if let Err(err) = write!(out, "{top}") {
                debug_assert!(!err.to_string().is_empty(), "String write never fails");
            }
            for &chunk in rest.iter().rev() {
                if let Err(err) = write!(out, "{chunk:09}") {
                    debug_assert!(!err.to_string().is_empty(), "String write never fails");
                }
            }
        }
        out
    }

    /// Append the canonical constant-key integer representation (`"I:0"`, `"I:-1"`, `"I:10000000000000000"`).
    pub(super) fn write_constant_key(&self, out: &mut String) {
        out.push_str("I:");
        let Some((&top, rest)) = self.limbs.split_last() else {
            out.push('0');
            return;
        };
        if self.sign == IntSign::Negative {
            out.push('-');
        }
        if let Err(err) = write!(out, "{top:x}") {
            debug_assert!(!err.to_string().is_empty(), "String write never fails");
        }
        for &limb in rest.iter().rev() {
            if let Err(err) = write!(out, "{limb:016x}") {
                debug_assert!(!err.to_string().is_empty(), "String write never fails");
            }
        }
    }

    /// Unary negation (`-self`).
    pub(super) fn negate(self) -> Self {
        ops::negate(self)
    }

    /// Bitwise inversion (`~self == -(self + 1)`).
    pub(super) fn bitnot(&self) -> Result<Self, BigIntError> {
        ops::bitnot(self)
    }

    /// Exact integer addition (`self + rhs`).
    pub(super) fn add(&self, rhs: &Self) -> Result<Self, BigIntError> {
        ops::add(self, rhs)
    }

    /// Exact integer subtraction (`self - rhs`).
    pub(super) fn sub(&self, rhs: &Self) -> Result<Self, BigIntError> {
        ops::sub(self, rhs)
    }

    /// Exact integer multiplication (`self * rhs`).
    pub(super) fn mul(&self, rhs: &Self) -> Result<Self, BigIntError> {
        ops::mul(self, rhs)
    }

    /// Exact Python floor division (`self // rhs`).
    pub(super) fn floor_div(&self, rhs: &Self) -> Result<Self, BigIntError> {
        ops::floor_div(self, rhs)
    }

    /// Exact Python floor modulo (`self % rhs`).
    pub(super) fn floor_mod(&self, rhs: &Self) -> Result<Self, BigIntError> {
        ops::floor_mod(self, rhs)
    }

    /// Exact Python true division (`self / rhs`) matching `CPython` `long_true_divide`.
    pub(super) fn true_div_f64(&self, rhs: &Self) -> Result<f64, BigIntError> {
        ops::true_div_f64(self, rhs)
    }

    /// Bounded exact Python exponentiation (`self ** rhs`).
    pub(super) fn pow(&self, rhs: &Self) -> Result<IntPowValue, BigIntError> {
        ops::pow(self, rhs)
    }

    /// Bounded exact left shift (`self << rhs`).
    pub(super) fn shl(&self, rhs: &Self) -> Result<Self, BigIntError> {
        ops::shl(self, rhs)
    }

    /// Exact Python arithmetic right shift (`self >> rhs`).
    pub(super) fn shr(&self, rhs: &Self) -> Result<Self, BigIntError> {
        ops::shr(self, rhs)
    }

    /// Exact infinite two's-complement Python bitwise operation (`&`, `|`, `^`).
    pub(super) fn bitop(&self, rhs: &Self, op: BitOp) -> Result<Self, BigIntError> {
        ops::bitop(self, rhs, op)
    }
}

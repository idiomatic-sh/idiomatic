//! Exact arithmetic, division, exponentiation, shift, and bitwise operations for [`BigInt`].

use super::{
    BigInt, BigIntError, BitOp, IntPowValue, IntSign, MAX_ARITH_BITS, MAX_ARITH_LIMBS,
    MAX_QUADRATIC_BITS, MAX_QUADRATIC_LIMBS, high_u64, low_u64, mag_bit, mag_bit_len,
    mag_bits_from, make_f64, shl_mag, trimmed_limbs,
};
use core::cmp::Ordering;
use ryo_language::Flag;
use std::borrow::Cow;

/// Compare two normalized little-endian magnitudes.
fn cmp_mag(lhs: &[u64], rhs: &[u64]) -> Ordering {
    lhs.len()
        .cmp(&rhs.len())
        .then_with(|| lhs.iter().rev().cmp(rhs.iter().rev()))
}

/// Add two unsigned magnitudes, enforcing `max_limbs`.
fn add_mag(lhs: &[u64], rhs: &[u64], max_limbs: usize) -> Result<Vec<u64>, BigIntError> {
    let len = lhs.len().max(rhs.len());
    let mut out = Vec::with_capacity(len.saturating_add(1_usize));
    let mut carry = 0_u128;
    for idx in 0_usize..len {
        let lhs_limb = u128::from(match lhs.get(idx) {
            Some(&val) => val,
            None => 0_u64,
        });
        let rhs_limb = u128::from(match rhs.get(idx) {
            Some(&val) => val,
            None => 0_u64,
        });
        let sum = lhs_limb + rhs_limb + carry;
        out.push(low_u64(sum));
        carry = u128::from(high_u64(sum));
    }
    if carry > 0_u128 {
        out.push(low_u64(carry));
    }
    let out = trimmed_limbs(out);
    if out.len() > max_limbs {
        return Err(BigIntError::LimitExceeded);
    }
    Ok(out)
}

/// Subtract `rhs` from `lhs` assuming `lhs >= rhs`.
fn sub_mag(lhs: &[u64], rhs: &[u64]) -> Vec<u64> {
    let mut out = Vec::with_capacity(lhs.len());
    let mut borrow = 0_u128;
    for (idx, &a_limb) in lhs.iter().enumerate() {
        let lhs_val = u128::from(a_limb);
        let rhs_val = u128::from(match rhs.get(idx) {
            Some(&val) => val,
            None => 0_u64,
        }) + borrow;
        if lhs_val >= rhs_val {
            out.push(low_u64(lhs_val - rhs_val));
            borrow = 0_u128;
        } else {
            out.push(low_u64((1_u128 << 64_u32) + lhs_val - rhs_val));
            borrow = 1_u128;
        }
    }
    trimmed_limbs(out)
}

/// Mutable output limb slice accumulator for schoolbook multiplication.
struct MulSlice<'buf>(&'buf mut [u64]);

impl MulSlice<'_> {
    /// Accumulate `factor * rhs` into `self[offset..]`.
    fn add_scaled(&mut self, offset: usize, factor: u128, rhs: &[u64]) {
        let mut carry = 0_u128;
        for (idx, &b_limb) in rhs.iter().enumerate() {
            let slot = offset + idx;
            let cur = u128::from(match self.0.get(slot) {
                Some(&val) => val,
                None => 0_u64,
            });
            let prod = factor * u128::from(b_limb) + cur + carry;
            if let Some(dest) = self.0.get_mut(slot) {
                *dest = low_u64(prod);
            }
            carry = u128::from(high_u64(prod));
        }
        if let Some(dest) = self.0.get_mut(offset + rhs.len()) {
            *dest = low_u64(u128::from(*dest) + carry);
        }
    }
}

/// Multiply two unsigned magnitudes, enforcing [`MAX_QUADRATIC_LIMBS`].
fn mul_mag(lhs: &[u64], rhs: &[u64]) -> Result<Vec<u64>, BigIntError> {
    if lhs.is_empty() || rhs.is_empty() {
        return Ok(Vec::new());
    }
    let est_bits = mag_bit_len(lhs).saturating_add(mag_bit_len(rhs));
    if est_bits > MAX_QUADRATIC_BITS.saturating_add(64_u32) {
        return Err(BigIntError::LimitExceeded);
    }
    let mut out = vec![0_u64; lhs.len().saturating_add(rhs.len())];
    let mut accum = MulSlice(&mut out);
    for (idx, &a_limb) in lhs.iter().enumerate() {
        accum.add_scaled(idx, u128::from(a_limb), rhs);
    }
    let out = trimmed_limbs(out);
    if out.len() > MAX_QUADRATIC_LIMBS {
        return Err(BigIntError::LimitExceeded);
    }
    Ok(out)
}

/// Shift an unsigned magnitude right by `shift` bits.
fn shr_mag(limbs: &[u64], shift: u32) -> Vec<u64> {
    if limbs.is_empty() || shift == 0_u32 {
        return limbs.to_vec();
    }
    let word_shift = usize::try_from(shift >> 6_u32).unwrap_or(usize::MAX);
    if word_shift >= limbs.len() {
        return Vec::new();
    }
    let bit_shift = shift & 63_u32;
    let mut out = Vec::with_capacity(limbs.len() - word_shift);
    if bit_shift == 0_u32 {
        if let Some(tail) = limbs.get(word_shift..) {
            out.extend_from_slice(tail);
        }
    } else {
        for idx in word_shift..limbs.len() {
            let lo = match limbs.get(idx) {
                Some(&val) => val,
                None => 0_u64,
            } >> bit_shift;
            let hi = match limbs.get(idx + 1_usize) {
                Some(&val) => val,
                None => 0_u64,
            } << (64_u32 - bit_shift);
            out.push(lo | hi);
        }
    }
    trimmed_limbs(out)
}

/// Convert a magnitude with `<= 2` limbs into `u128`.
fn mag_to_u128(limbs: &[u64]) -> u128 {
    let lo = u128::from(match limbs.first() {
        Some(&val) => val,
        None => 0_u64,
    });
    let hi = u128::from(match limbs.get(1_usize) {
        Some(&val) => val,
        None => 0_u64,
    });
    lo | (hi << 64_u32)
}

/// Convert a `u128` into normalized little-endian `u64` limbs.
fn u128_to_mag(val: u128) -> Vec<u64> {
    if val == 0_u128 {
        return Vec::new();
    }
    let lo = low_u64(val);
    let hi = high_u64(val);
    if hi == 0_u64 { vec![lo] } else { vec![lo, hi] }
}

/// In-place remainder register for binary long division.
struct RemAccum {
    /// Little-endian normalized remainder limbs.
    limbs: Vec<u64>,
}

impl RemAccum {
    /// Shift the remainder left by 1 bit and insert `bit` at bit 0.
    fn shl1_insert_bit(&mut self, bit: u64) {
        let mut carry = bit;
        for limb in &mut self.limbs {
            let next_carry = *limb >> 63_u32;
            *limb = (*limb << 1_u32) | carry;
            carry = next_carry;
        }
        if carry != 0_u64 {
            self.limbs.push(carry);
        }
    }

    /// Subtract `rhs` from `self` in place assuming `self >= rhs`.
    fn sub_in_place(&mut self, rhs: &[u64]) {
        let mut borrow = 0_u128;
        for (idx, slot) in self.limbs.iter_mut().enumerate() {
            let lhs_val = u128::from(*slot);
            let rhs_val = u128::from(match rhs.get(idx) {
                Some(&val) => val,
                None => 0_u64,
            }) + borrow;
            if lhs_val >= rhs_val {
                *slot = low_u64(lhs_val - rhs_val);
                borrow = 0_u128;
            } else {
                *slot = low_u64((1_u128 << 64_u32) + lhs_val - rhs_val);
                borrow = 1_u128;
            }
        }
        while self.limbs.last() == Some(&0_u64) {
            let popped = self.limbs.pop();
            debug_assert_eq!(popped, Some(0_u64), "trailing zero limb popped");
        }
    }
}

/// Exact unsigned division returning `(quotient, remainder)` for non-zero `rhs`.
fn div_rem_mag(lhs: &[u64], rhs: &[u64]) -> Result<(Vec<u64>, Vec<u64>), BigIntError> {
    match cmp_mag(lhs, rhs) {
        Ordering::Less => return Ok((Vec::new(), lhs.to_vec())),
        Ordering::Equal => return Ok((vec![1_u64], Vec::new())),
        Ordering::Greater => {}
    }
    if lhs.len() <= 2_usize && rhs.len() <= 2_usize {
        let lhs_u = mag_to_u128(lhs);
        let rhs_u = mag_to_u128(rhs);
        return Ok((u128_to_mag(lhs_u / rhs_u), u128_to_mag(lhs_u % rhs_u)));
    }
    if lhs.len() > MAX_QUADRATIC_LIMBS || rhs.len() > MAX_QUADRATIC_LIMBS {
        return Err(BigIntError::LimitExceeded);
    }
    let total_bits = mag_bit_len(lhs);
    let q_words = usize::try_from(total_bits.div_ceil(64_u32)).unwrap_or(0_usize);
    let mut quot = vec![0_u64; q_words];
    let mut rem = RemAccum {
        limbs: Vec::with_capacity(rhs.len().saturating_add(1_usize)),
    };
    for bit_idx in (0_u32..total_bits).rev() {
        let bit = mag_bit(lhs, bit_idx);
        rem.shl1_insert_bit(bit);
        if cmp_mag(&rem.limbs, rhs) != Ordering::Less {
            rem.sub_in_place(rhs);
            let word = usize::try_from(bit_idx >> 6_u32).unwrap_or(usize::MAX);
            if let Some(slot) = quot.get_mut(word) {
                *slot |= 1_u64 << (bit_idx & 63_u32);
            }
        }
    }
    Ok((trimmed_limbs(quot), trimmed_limbs(rem.limbs)))
}

/// Convert signed `BigInt` into two's-complement padded words of length `width` (`sign_ext` word).
fn to_twos_complement(val: &BigInt, width: usize) -> (Vec<u64>, u64) {
    let mut words = vec![0_u64; width];
    if val.sign == IntSign::NonNegative {
        for (idx, &limb) in val.limbs.iter().enumerate() {
            if let Some(dest) = words.get_mut(idx) {
                *dest = limb;
            }
        }
        return (words, 0_u64);
    }
    let mut carry = 1_u128;
    for (idx, dest) in words.iter_mut().enumerate() {
        let inv = u128::from(!match val.limbs.get(idx) {
            Some(&limb) => limb,
            None => 0_u64,
        });
        let sum = inv + carry;
        *dest = low_u64(sum);
        carry = u128::from(high_u64(sum));
    }
    (words, u64::MAX)
}

/// Convert two's-complement words plus `sign_word` (`0` or `u64::MAX`) back to a [`BigInt`].
fn from_twos_complement(mut words: Vec<u64>, sign_word: u64) -> Result<BigInt, BigIntError> {
    if sign_word == 0_u64 {
        let words = trimmed_limbs(words);
        if words.len() > MAX_ARITH_LIMBS {
            return Err(BigIntError::LimitExceeded);
        }
        return Ok(BigInt {
            sign: IntSign::NonNegative,
            limbs: words,
        });
    }
    let mut carry = 1_u128;
    for slot in &mut words {
        let sum = u128::from(!*slot) + carry;
        *slot = low_u64(sum);
        carry = u128::from(high_u64(sum));
    }
    if carry > 0_u128 {
        words.push(low_u64(carry));
    }
    let words = trimmed_limbs(words);
    if words.len() > MAX_ARITH_LIMBS {
        return Err(BigIntError::LimitExceeded);
    }
    Ok(BigInt::from_parts(IntSign::Negative, words))
}

/// Unary negation (`-val`).
pub(super) fn negate(val: BigInt) -> BigInt {
    if val.limbs.is_empty() {
        return val;
    }
    let sign = match val.sign {
        IntSign::NonNegative => IntSign::Negative,
        IntSign::Negative => IntSign::NonNegative,
    };
    BigInt {
        sign,
        limbs: val.limbs,
    }
}

/// Enforce the bounded linear arithmetic limb limit on an input operand.
#[inline]
const fn check_arith_bounds(val: &BigInt) -> Result<(), BigIntError> {
    if val.limbs.len() > MAX_ARITH_LIMBS {
        return Err(BigIntError::LimitExceeded);
    }
    Ok(())
}

/// Bitwise inversion (`~val == -(val + 1)`).
pub(super) fn bitnot(val: &BigInt) -> Result<BigInt, BigIntError> {
    check_arith_bounds(val)?;
    let one = BigInt::from_u64(1_u64);
    Ok(negate(add(val, &one)?))
}

/// Exact integer addition (`lhs + rhs`).
pub(super) fn add(lhs: &BigInt, rhs: &BigInt) -> Result<BigInt, BigIntError> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    if lhs.sign == rhs.sign {
        let limbs = add_mag(&lhs.limbs, &rhs.limbs, MAX_ARITH_LIMBS)?;
        return Ok(BigInt::from_parts(lhs.sign, limbs));
    }
    match cmp_mag(&lhs.limbs, &rhs.limbs) {
        Ordering::Equal => Ok(BigInt::zero()),
        Ordering::Greater => Ok(BigInt::from_parts(
            lhs.sign,
            sub_mag(&lhs.limbs, &rhs.limbs),
        )),
        Ordering::Less => Ok(BigInt::from_parts(
            rhs.sign,
            sub_mag(&rhs.limbs, &lhs.limbs),
        )),
    }
}

/// Exact integer subtraction (`lhs - rhs`).
pub(super) fn sub(lhs: &BigInt, rhs: &BigInt) -> Result<BigInt, BigIntError> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    add(lhs, &negate(rhs.clone()))
}

/// Exact integer multiplication (`lhs * rhs`).
pub(super) fn mul(lhs: &BigInt, rhs: &BigInt) -> Result<BigInt, BigIntError> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    let limbs = mul_mag(&lhs.limbs, &rhs.limbs)?;
    let sign = if lhs.sign == rhs.sign {
        IntSign::NonNegative
    } else {
        IntSign::Negative
    };
    Ok(BigInt::from_parts(sign, limbs))
}

/// Exact Python floor division (`lhs // rhs`).
pub(super) fn floor_div(lhs: &BigInt, rhs: &BigInt) -> Result<BigInt, BigIntError> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    if rhs.is_zero() == Flag::Raised {
        return Err(BigIntError::DomainError);
    }
    let (q_limbs, r_limbs) = div_rem_mag(&lhs.limbs, &rhs.limbs)?;
    let sign = if lhs.sign == rhs.sign {
        IntSign::NonNegative
    } else {
        IntSign::Negative
    };
    let quot = BigInt::from_parts(sign, q_limbs);
    if !r_limbs.is_empty() && lhs.sign != rhs.sign {
        sub(&quot, &BigInt::from_u64(1_u64))
    } else {
        Ok(quot)
    }
}

/// Exact Python floor modulo (`lhs % rhs`).
pub(super) fn floor_mod(lhs: &BigInt, rhs: &BigInt) -> Result<BigInt, BigIntError> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    if rhs.is_zero() == Flag::Raised {
        return Err(BigIntError::DomainError);
    }
    let (_, r_limbs) = div_rem_mag(&lhs.limbs, &rhs.limbs)?;
    if r_limbs.is_empty() {
        return Ok(BigInt::zero());
    }
    let rem = BigInt::from_parts(lhs.sign, r_limbs);
    if lhs.sign == rhs.sign {
        Ok(rem)
    } else {
        add(&rem, rhs)
    }
}

/// Exact Python true division (`lhs / rhs`) matching `CPython` `long_true_divide`.
pub(super) fn true_div_f64(lhs: &BigInt, rhs: &BigInt) -> Result<f64, BigIntError> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    if rhs.is_zero() == Flag::Raised {
        return Err(BigIntError::DomainError);
    }
    let out_sign = if lhs.sign == rhs.sign {
        IntSign::NonNegative
    } else {
        IntSign::Negative
    };
    if lhs.is_zero() == Flag::Raised {
        return Ok(make_f64(out_sign, 0_u64, 0_u64));
    }
    let ab = mag_bit_len(&lhs.limbs);
    let bb = mag_bit_len(&rhs.limbs);
    if ab <= 53_u32 && bb <= 53_u32 {
        let num = lhs.to_f64()?;
        let den = rhs.to_f64()?;
        return Ok(num / den);
    }
    let ab_i = i32::try_from(ab).unwrap_or(i32::MAX);
    let bb_i = i32::try_from(bb).unwrap_or(i32::MAX);
    let bit_diff = ab_i - bb_i;
    if bit_diff > 1025_i32 {
        return Err(BigIntError::FloatOverflow);
    }
    if bit_diff < -1076_i32 {
        return Ok(make_f64(out_sign, 0_u64, 0_u64));
    }
    let (num, den): (Cow<'_, [u64]>, Cow<'_, [u64]>) = if bit_diff <= 54_i32 {
        let shift = u32::try_from(54_i32 - bit_diff).unwrap_or(0_u32);
        (
            Cow::Owned(shl_mag(&lhs.limbs, shift, MAX_QUADRATIC_LIMBS + 34_usize)?),
            Cow::Borrowed(&rhs.limbs),
        )
    } else {
        let shift = u32::try_from(bit_diff - 54_i32).unwrap_or(0_u32);
        (
            Cow::Borrowed(&lhs.limbs),
            Cow::Owned(shl_mag(&rhs.limbs, shift, MAX_QUADRATIC_LIMBS + 34_usize)?),
        )
    };
    let (q_limbs, r_limbs) = div_rem_mag(&num, &den)?;
    let quot = mag_bits_from(&q_limbs, 0_u32);
    let q_bits = 64_u32 - quot.leading_zeros();
    let extra = q_bits.saturating_sub(53_u32);
    let mut exp = bit_diff - 54_i32 + i32::try_from(q_bits.saturating_sub(1_u32)).unwrap_or(0_i32);
    if exp < -1075_i32 {
        return Ok(make_f64(out_sign, 0_u64, 0_u64));
    }
    if exp < -1022_i32 {
        let sub_extra = u32::try_from(-1022_i32 - exp).unwrap_or(0_u32);
        let total_shift = extra + sub_extra;
        let mut sig = quot >> total_shift;
        let round_bit = (quot >> (total_shift - 1_u32)) & 1_u64;
        let sticky =
            (quot & ((1_u64 << (total_shift - 1_u32)) - 1_u64)) != 0_u64 || !r_limbs.is_empty();
        if round_bit == 1_u64 && (sticky || (sig & 1_u64) == 1_u64) {
            sig += 1_u64;
        }
        if sig == (1_u64 << 52_u32) {
            return Ok(make_f64(out_sign, 1_u64, 0_u64));
        }
        return Ok(make_f64(out_sign, 0_u64, sig));
    }
    let mut sig53 = quot >> extra;
    let round_bit = (quot >> (extra - 1_u32)) & 1_u64;
    let sticky = (quot & ((1_u64 << (extra - 1_u32)) - 1_u64)) != 0_u64 || !r_limbs.is_empty();
    if round_bit == 1_u64 && (sticky || (sig53 & 1_u64) == 1_u64) {
        sig53 += 1_u64;
        if sig53 == (1_u64 << 53_u32) {
            sig53 >>= 1_u32;
            exp += 1_i32;
        }
    }
    if exp > 1023_i32 {
        return Err(BigIntError::FloatOverflow);
    }
    let exp_bits = u64::try_from(exp + 1023_i32).unwrap_or(0_u64);
    let mantissa = sig53 & ((1_u64 << 52_u32) - 1_u64);
    Ok(make_f64(out_sign, exp_bits, mantissa))
}

/// Classification of whether an unsigned magnitude is an exact power of two (`2^k`).
enum Pow2Base {
    /// Exact power of two `2^shift`.
    PowerOfTwo(u32),
    /// Not a power of two.
    General,
}

/// Detect whether normalized non-empty `limbs` equals `2^k` for some `k`.
fn classify_pow2_base(limbs: &[u64]) -> Pow2Base {
    let Some((&top, lower)) = limbs.split_last() else {
        return Pow2Base::General;
    };
    if !top.is_power_of_two() || lower.iter().any(|&limb| limb != 0_u64) {
        return Pow2Base::General;
    }
    let low_bits = u32::try_from(lower.len())
        .unwrap_or(u32::MAX)
        .saturating_mul(64_u32);
    Pow2Base::PowerOfTwo(low_bits.saturating_add(top.trailing_zeros()))
}

/// Preallocated zero-allocation-in-loop workspace for bounded binary exponentiation.
struct PowWorkspace {
    /// Accumulated magnitude buffer (active prefix is `..acc_len`).
    acc: Vec<u64>,
    /// Active normalized limb count in `acc`.
    acc_len: usize,
    /// Repeatedly squared base magnitude buffer (active prefix is `..base_len`).
    base: Vec<u64>,
    /// Active normalized limb count in `base`.
    base_len: usize,
    /// Scratch product buffer swapped with `acc` or `base` after each multiplication.
    scratch: Vec<u64>,
}

impl PowWorkspace {
    /// Allocate right-sized limb workspaces initialized to `acc = 1`, `base = |lhs|`.
    fn new(lhs_limbs: &[u64], buf_limbs: usize) -> Self {
        let mut acc = vec![0_u64; buf_limbs];
        if let Some(first) = acc.first_mut() {
            *first = 1_u64;
        }
        let mut base = vec![0_u64; buf_limbs];
        let base_len = lhs_limbs.len();
        if let Some(dest) = base.get_mut(..base_len) {
            dest.copy_from_slice(lhs_limbs);
        }
        Self {
            acc,
            acc_len: 1_usize,
            base,
            base_len,
            scratch: vec![0_u64; buf_limbs],
        }
    }

    /// Multiply `acc` by `base` in place using `self.scratch` without heap allocation.
    fn mul_acc_by_base(&mut self) -> Result<(), BigIntError> {
        let Some(lhs) = self.acc.get(..self.acc_len) else {
            return Err(BigIntError::LimitExceeded);
        };
        let Some(rhs) = self.base.get(..self.base_len) else {
            return Err(BigIntError::LimitExceeded);
        };
        if mag_bit_len(lhs).saturating_add(mag_bit_len(rhs))
            > MAX_QUADRATIC_BITS.saturating_add(64_u32)
        {
            return Err(BigIntError::LimitExceeded);
        }
        let needed = lhs.len().saturating_add(rhs.len());
        let Some(dst) = self.scratch.get_mut(..needed) else {
            return Err(BigIntError::LimitExceeded);
        };
        dst.fill(0_u64);
        let mut accum = MulSlice(dst);
        for (idx, &a_limb) in lhs.iter().enumerate() {
            accum.add_scaled(idx, u128::from(a_limb), rhs);
        }
        let mut new_len = 0_usize;
        for (idx, &limb) in self.scratch.iter().take(needed).enumerate() {
            if limb != 0_u64 {
                new_len = idx + 1_usize;
            }
        }
        if new_len > MAX_QUADRATIC_LIMBS {
            return Err(BigIntError::LimitExceeded);
        }
        core::mem::swap(&mut self.acc, &mut self.scratch);
        self.acc_len = new_len;
        Ok(())
    }

    /// Square `base` in place using `self.scratch` without heap allocation.
    fn square_base(&mut self) -> Result<(), BigIntError> {
        let Some(src) = self.base.get(..self.base_len) else {
            return Err(BigIntError::LimitExceeded);
        };
        if mag_bit_len(src).saturating_mul(2_u32) > MAX_QUADRATIC_BITS.saturating_add(64_u32) {
            return Err(BigIntError::LimitExceeded);
        }
        let needed = src.len().saturating_mul(2_usize);
        let Some(dst) = self.scratch.get_mut(..needed) else {
            return Err(BigIntError::LimitExceeded);
        };
        dst.fill(0_u64);
        let mut accum = MulSlice(dst);
        for (idx, &a_limb) in src.iter().enumerate() {
            accum.add_scaled(idx, u128::from(a_limb), src);
        }
        let mut new_len = 0_usize;
        for (idx, &limb) in self.scratch.iter().take(needed).enumerate() {
            if limb != 0_u64 {
                new_len = idx + 1_usize;
            }
        }
        if new_len > MAX_QUADRATIC_LIMBS {
            return Err(BigIntError::LimitExceeded);
        }
        core::mem::swap(&mut self.base, &mut self.scratch);
        self.base_len = new_len;
        Ok(())
    }

    /// Consume the workspace into a normalized [`BigInt`] with `sign`.
    fn into_bigint(mut self, sign: IntSign) -> BigInt {
        self.acc.truncate(self.acc_len);
        self.acc.shrink_to_fit();
        BigInt::from_parts(sign, self.acc)
    }
}

/// Bounded exact Python exponentiation (`lhs ** rhs`).
pub(super) fn pow(lhs: &BigInt, rhs: &BigInt) -> Result<IntPowValue, BigIntError> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    if rhs.is_zero() == Flag::Raised {
        return Ok(IntPowValue::Int(BigInt::from_u64(1_u64)));
    }
    if rhs.sign == IntSign::Negative {
        if lhs.is_zero() == Flag::Raised {
            return Err(BigIntError::DomainError);
        }
        let base = lhs.to_f64()?;
        let exp = rhs.to_f64()?;
        let res = base.powf(exp);
        if !res.is_finite() {
            return Err(BigIntError::FloatOverflow);
        }
        return Ok(IntPowValue::Float(res));
    }
    if lhs.is_zero() == Flag::Raised {
        return Ok(IntPowValue::Int(BigInt::zero()));
    }
    if lhs.limbs.as_slice() == [1_u64] {
        if lhs.sign == IntSign::NonNegative {
            return Ok(IntPowValue::Int(BigInt::from_u64(1_u64)));
        }
        let odd = (rhs.limbs.first().copied().unwrap_or(0_u64) & 1_u64) == 1_u64;
        let val = if odd {
            negate(BigInt::from_u64(1_u64))
        } else {
            BigInt::from_u64(1_u64)
        };
        return Ok(IntPowValue::Int(val));
    }
    let mut exp = rhs.as_u32()?;
    let out_sign = if lhs.sign == IntSign::Negative && (exp & 1_u32) == 1_u32 {
        IntSign::Negative
    } else {
        IntSign::NonNegative
    };
    if let Pow2Base::PowerOfTwo(base_shift) = classify_pow2_base(&lhs.limbs) {
        let total_shift = base_shift
            .checked_mul(exp)
            .ok_or(BigIntError::LimitExceeded)?;
        if total_shift >= MAX_ARITH_BITS {
            return Err(BigIntError::LimitExceeded);
        }
        let limbs = shl_mag(&[1_u64], total_shift, MAX_ARITH_LIMBS)?;
        return Ok(IntPowValue::Int(BigInt::from_parts(out_sign, limbs)));
    }
    let base_bits = mag_bit_len(&lhs.limbs);
    let min_bits = base_bits.saturating_sub(1_u32).saturating_mul(exp);
    if min_bits >= MAX_QUADRATIC_BITS {
        return Err(BigIntError::LimitExceeded);
    }
    let max_bits = base_bits
        .saturating_mul(exp)
        .min(MAX_QUADRATIC_BITS.saturating_add(64_u32));
    let buf_limbs = usize::try_from(max_bits.div_ceil(64_u32))
        .unwrap_or(MAX_QUADRATIC_LIMBS)
        .saturating_add(4_usize)
        .min(MAX_QUADRATIC_LIMBS.saturating_add(4_usize))
        .max(lhs.limbs.len().saturating_add(2_usize));
    let mut workspace = PowWorkspace::new(&lhs.limbs, buf_limbs);
    while exp > 0_u32 {
        if (exp & 1_u32) == 1_u32 {
            workspace.mul_acc_by_base()?;
        }
        exp >>= 1_u32;
        if exp > 0_u32 {
            workspace.square_base()?;
        }
    }
    Ok(IntPowValue::Int(workspace.into_bigint(out_sign)))
}

/// Bounded exact left shift (`lhs << rhs`).
pub(super) fn shl(lhs: &BigInt, rhs: &BigInt) -> Result<BigInt, BigIntError> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    if rhs.sign == IntSign::Negative {
        return Err(BigIntError::DomainError);
    }
    if lhs.is_zero() == Flag::Raised {
        return Ok(BigInt::zero());
    }
    let shift = rhs.as_u32()?;
    if shift >= MAX_ARITH_BITS {
        return Err(BigIntError::LimitExceeded);
    }
    let limbs = shl_mag(&lhs.limbs, shift, MAX_ARITH_LIMBS)?;
    Ok(BigInt::from_parts(lhs.sign, limbs))
}

/// Exact Python arithmetic right shift (`lhs >> rhs`).
pub(super) fn shr(lhs: &BigInt, rhs: &BigInt) -> Result<BigInt, BigIntError> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    if rhs.sign == IntSign::Negative {
        return Err(BigIntError::DomainError);
    }
    if lhs.is_zero() == Flag::Raised {
        return Ok(BigInt::zero());
    }
    let Ok(shift) = rhs.as_u32() else {
        return Ok(match lhs.sign {
            IntSign::NonNegative => BigInt::zero(),
            IntSign::Negative => negate(BigInt::from_u64(1_u64)),
        });
    };
    if lhs.sign == IntSign::NonNegative {
        return Ok(BigInt::from_parts(
            IntSign::NonNegative,
            shr_mag(&lhs.limbs, shift),
        ));
    }
    let mag_minus_one = sub_mag(&lhs.limbs, &[1_u64]);
    let shifted = shr_mag(&mag_minus_one, shift);
    let mag = add_mag(&shifted, &[1_u64], MAX_ARITH_LIMBS)?;
    Ok(BigInt::from_parts(IntSign::Negative, mag))
}

/// Exact infinite two's-complement Python bitwise operation (`&`, `|`, `^`).
pub(super) fn bitop(lhs: &BigInt, rhs: &BigInt, op: BitOp) -> Result<BigInt, BigIntError> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    let width = lhs.limbs.len().max(rhs.limbs.len()).saturating_add(1_usize);
    let (a_words, a_sign) = to_twos_complement(lhs, width);
    let (b_words, b_sign) = to_twos_complement(rhs, width);
    let mut out = Vec::with_capacity(width);
    for (&lhs_w, &rhs_w) in a_words.iter().zip(&b_words) {
        out.push(match op {
            BitOp::And => lhs_w & rhs_w,
            BitOp::Or => lhs_w | rhs_w,
            BitOp::Xor => lhs_w ^ rhs_w,
        });
    }
    let out_sign = match op {
        BitOp::And => a_sign & b_sign,
        BitOp::Or => a_sign | b_sign,
        BitOp::Xor => a_sign ^ b_sign,
    };
    from_twos_complement(out, out_sign)
}

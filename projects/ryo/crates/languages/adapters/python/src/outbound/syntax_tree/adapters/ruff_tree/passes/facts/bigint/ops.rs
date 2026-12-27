//! Exact arithmetic, division, exponentiation, shift, and bitwise operations for [`BigInt`].

use super::super::super::super::types::FactMiss;
use super::{
    BigInt, BitOp, IntPowValue, IntSign, MAX_BITS, MAX_LIMBS, high_u32, low_u32, mag_bit,
    mag_bit_len, mag_bits_from, make_f64, shl_mag, trimmed_limbs,
};
use core::cmp::Ordering;
use ryo_language::Flag;
use std::borrow::Cow;

/// Compare two normalized little-endian magnitudes.
fn cmp_mag(lhs: &[u32], rhs: &[u32]) -> Ordering {
    lhs.len()
        .cmp(&rhs.len())
        .then_with(|| lhs.iter().rev().cmp(rhs.iter().rev()))
}

/// Add two unsigned magnitudes, enforcing `max_limbs`.
fn add_mag(lhs: &[u32], rhs: &[u32], max_limbs: usize) -> Result<Vec<u32>, FactMiss> {
    let len = lhs.len().max(rhs.len());
    let mut out = Vec::with_capacity(len.saturating_add(1_usize));
    let mut carry = 0_u64;
    for idx in 0_usize..len {
        let lhs_limb = u64::from(match lhs.get(idx) {
            Some(&val) => val,
            None => 0_u32,
        });
        let rhs_limb = u64::from(match rhs.get(idx) {
            Some(&val) => val,
            None => 0_u32,
        });
        let sum = lhs_limb + rhs_limb + carry;
        out.push(low_u32(sum));
        carry = u64::from(high_u32(sum));
    }
    if carry > 0_u64 {
        out.push(low_u32(carry));
    }
    let out = trimmed_limbs(out);
    if out.len() > max_limbs {
        return Err(FactMiss::Overflow);
    }
    Ok(out)
}

/// Subtract `rhs` from `lhs` assuming `lhs >= rhs`.
fn sub_mag(lhs: &[u32], rhs: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(lhs.len());
    let mut borrow = 0_u64;
    for (idx, &a_limb) in lhs.iter().enumerate() {
        let lhs_val = u64::from(a_limb);
        let rhs_val = u64::from(match rhs.get(idx) {
            Some(&val) => val,
            None => 0_u32,
        }) + borrow;
        if lhs_val >= rhs_val {
            out.push(low_u32(lhs_val - rhs_val));
            borrow = 0_u64;
        } else {
            out.push(low_u32((1_u64 << 32_u32) + lhs_val - rhs_val));
            borrow = 1_u64;
        }
    }
    trimmed_limbs(out)
}

/// Mutable output limb slice accumulator for schoolbook multiplication.
struct MulSlice<'buf>(&'buf mut [u32]);

impl MulSlice<'_> {
    /// Accumulate `factor * rhs` into `self[offset..]` (bounded by `MAX_LIMBS`).
    fn add_scaled(&mut self, offset: usize, factor: u64, rhs: &[u32]) {
        let mut carry = 0_u64;
        for (idx, &b_limb) in rhs.iter().enumerate() {
            let slot = offset + idx;
            let cur = u64::from(match self.0.get(slot) {
                Some(&val) => val,
                None => 0_u32,
            });
            let prod = factor * u64::from(b_limb) + cur + carry;
            if let Some(dest) = self.0.get_mut(slot) {
                *dest = low_u32(prod);
            }
            carry = u64::from(high_u32(prod));
        }
        if let Some(dest) = self.0.get_mut(offset + rhs.len()) {
            *dest = low_u32(u64::from(*dest) + carry);
        }
    }
}

/// Multiply two unsigned magnitudes, enforcing `MAX_LIMBS`.
fn mul_mag(lhs: &[u32], rhs: &[u32]) -> Result<Vec<u32>, FactMiss> {
    if lhs.is_empty() || rhs.is_empty() {
        return Ok(Vec::new());
    }
    let est_bits = mag_bit_len(lhs).saturating_add(mag_bit_len(rhs));
    if est_bits > MAX_BITS.saturating_add(32_u32) {
        return Err(FactMiss::Overflow);
    }
    let mut out = vec![0_u32; lhs.len().saturating_add(rhs.len())];
    let mut accum = MulSlice(&mut out);
    for (idx, &a_limb) in lhs.iter().enumerate() {
        accum.add_scaled(idx, u64::from(a_limb), rhs);
    }
    let out = trimmed_limbs(out);
    if out.len() > MAX_LIMBS {
        return Err(FactMiss::Overflow);
    }
    Ok(out)
}

/// Shift an unsigned magnitude right by `shift` bits.
fn shr_mag(limbs: &[u32], shift: u32) -> Vec<u32> {
    if limbs.is_empty() || shift == 0_u32 {
        return limbs.to_vec();
    }
    let word_shift = usize::try_from(shift >> 5_u32).unwrap_or(usize::MAX);
    if word_shift >= limbs.len() {
        return Vec::new();
    }
    let bit_shift = shift & 31_u32;
    let mut out = Vec::with_capacity(limbs.len() - word_shift);
    if bit_shift == 0_u32 {
        if let Some(tail) = limbs.get(word_shift..) {
            out.extend_from_slice(tail);
        }
    } else {
        for idx in word_shift..limbs.len() {
            let lo = match limbs.get(idx) {
                Some(&val) => val,
                None => 0_u32,
            } >> bit_shift;
            let hi = match limbs.get(idx + 1_usize) {
                Some(&val) => val,
                None => 0_u32,
            } << (32_u32 - bit_shift);
            out.push(lo | hi);
        }
    }
    trimmed_limbs(out)
}

/// Convert a magnitude with `<= 4` limbs into `u128`.
fn mag_to_u128(limbs: &[u32]) -> u128 {
    let mut acc = 0_u128;
    for (idx, &limb) in limbs.iter().take(4_usize).enumerate() {
        let shift = u32::try_from(idx * 32_usize).unwrap_or(0_u32);
        acc |= u128::from(limb) << shift;
    }
    acc
}

/// Convert a `u128` into normalized little-endian `u32` limbs.
fn u128_to_mag(mut val: u128) -> Vec<u32> {
    let mut out = Vec::with_capacity(4_usize);
    while val > 0_u128 {
        out.push(low_u32(
            u64::try_from(val & 0xffff_ffff_u128).unwrap_or(0_u64),
        ));
        val >>= 32_u32;
    }
    out
}

/// In-place remainder register for binary long division.
struct RemAccum {
    /// Little-endian normalized remainder limbs.
    limbs: Vec<u32>,
}

impl RemAccum {
    /// Shift the remainder left by 1 bit and insert `bit` at bit 0.
    fn shl1_insert_bit(&mut self, bit: u32) {
        let mut carry = bit;
        for limb in &mut self.limbs {
            let next_carry = *limb >> 31_u32;
            *limb = (*limb << 1_u32) | carry;
            carry = next_carry;
        }
        if carry != 0_u32 {
            self.limbs.push(carry);
        }
    }

    /// Subtract `rhs` from `self` in place assuming `self >= rhs`.
    fn sub_in_place(&mut self, rhs: &[u32]) {
        let mut borrow = 0_u64;
        for (idx, slot) in self.limbs.iter_mut().enumerate() {
            let lhs_val = u64::from(*slot);
            let rhs_val = u64::from(match rhs.get(idx) {
                Some(&val) => val,
                None => 0_u32,
            }) + borrow;
            if lhs_val >= rhs_val {
                *slot = low_u32(lhs_val - rhs_val);
                borrow = 0_u64;
            } else {
                *slot = low_u32((1_u64 << 32_u32) + lhs_val - rhs_val);
                borrow = 1_u64;
            }
        }
        while self.limbs.last() == Some(&0_u32) {
            let popped = self.limbs.pop();
            debug_assert_eq!(popped, Some(0_u32), "trailing zero limb popped");
        }
    }
}

/// Exact unsigned division returning `(quotient, remainder)` for non-zero `rhs`.
fn div_rem_mag(lhs: &[u32], rhs: &[u32]) -> (Vec<u32>, Vec<u32>) {
    match cmp_mag(lhs, rhs) {
        Ordering::Less => return (Vec::new(), lhs.to_vec()),
        Ordering::Equal => return (vec![1_u32], Vec::new()),
        Ordering::Greater => {}
    }
    if lhs.len() <= 4_usize && rhs.len() <= 4_usize {
        let lhs_u = mag_to_u128(lhs);
        let rhs_u = mag_to_u128(rhs);
        return (u128_to_mag(lhs_u / rhs_u), u128_to_mag(lhs_u % rhs_u));
    }
    let total_bits = mag_bit_len(lhs);
    let q_words = usize::try_from(total_bits.div_ceil(32_u32)).unwrap_or(0_usize);
    let mut quot = vec![0_u32; q_words];
    let mut rem = RemAccum {
        limbs: Vec::with_capacity(rhs.len().saturating_add(1_usize)),
    };
    for bit_idx in (0_u32..total_bits).rev() {
        let bit = u32::try_from(mag_bit(lhs, bit_idx)).unwrap_or(0_u32);
        rem.shl1_insert_bit(bit);
        if cmp_mag(&rem.limbs, rhs) != Ordering::Less {
            rem.sub_in_place(rhs);
            let word = usize::try_from(bit_idx >> 5_u32).unwrap_or(usize::MAX);
            if let Some(slot) = quot.get_mut(word) {
                *slot |= 1_u32 << (bit_idx & 31_u32);
            }
        }
    }
    (trimmed_limbs(quot), trimmed_limbs(rem.limbs))
}

/// Convert signed `BigInt` into two's-complement padded words of length `width` (`sign_ext` word).
fn to_twos_complement(val: &BigInt, width: usize) -> (Vec<u32>, u32) {
    let mut words = vec![0_u32; width];
    if val.sign == IntSign::NonNegative {
        for (idx, &limb) in val.limbs.iter().enumerate() {
            if let Some(dest) = words.get_mut(idx) {
                *dest = limb;
            }
        }
        return (words, 0_u32);
    }
    let mut carry = 1_u64;
    for (idx, dest) in words.iter_mut().enumerate() {
        let inv = u64::from(!match val.limbs.get(idx) {
            Some(&limb) => limb,
            None => 0_u32,
        });
        let sum = inv + carry;
        *dest = low_u32(sum);
        carry = u64::from(high_u32(sum));
    }
    (words, u32::MAX)
}

/// Convert two's-complement words plus `sign_word` (`0` or `u32::MAX`) back to a [`BigInt`].
fn from_twos_complement(mut words: Vec<u32>, sign_word: u32) -> Result<BigInt, FactMiss> {
    if sign_word == 0_u32 {
        let words = trimmed_limbs(words);
        if words.len() > MAX_LIMBS {
            return Err(FactMiss::Overflow);
        }
        return Ok(BigInt {
            sign: IntSign::NonNegative,
            limbs: words,
        });
    }
    let mut carry = 1_u64;
    for slot in &mut words {
        let sum = u64::from(!*slot) + carry;
        *slot = low_u32(sum);
        carry = u64::from(high_u32(sum));
    }
    if carry > 0_u64 {
        words.push(low_u32(carry));
    }
    let words = trimmed_limbs(words);
    if words.len() > MAX_LIMBS {
        return Err(FactMiss::Overflow);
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

/// Enforce the bounded arithmetic limb limit on an input operand before running arithmetic.
#[inline]
const fn check_arith_bounds(val: &BigInt) -> Result<(), FactMiss> {
    if val.limbs.len() > MAX_LIMBS {
        return Err(FactMiss::Overflow);
    }
    Ok(())
}

/// Bitwise inversion (`~val == -(val + 1)`).
pub(super) fn bitnot(val: &BigInt) -> Result<BigInt, FactMiss> {
    check_arith_bounds(val)?;
    let one = BigInt::from_u64(1_u64);
    Ok(negate(add(val, &one)?))
}

/// Exact integer addition (`lhs + rhs`).
pub(super) fn add(lhs: &BigInt, rhs: &BigInt) -> Result<BigInt, FactMiss> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    if lhs.sign == rhs.sign {
        let limbs = add_mag(&lhs.limbs, &rhs.limbs, MAX_LIMBS)?;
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
pub(super) fn sub(lhs: &BigInt, rhs: &BigInt) -> Result<BigInt, FactMiss> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    add(lhs, &negate(rhs.clone()))
}

/// Exact integer multiplication (`lhs * rhs`).
pub(super) fn mul(lhs: &BigInt, rhs: &BigInt) -> Result<BigInt, FactMiss> {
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
pub(super) fn floor_div(lhs: &BigInt, rhs: &BigInt) -> Result<BigInt, FactMiss> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    if rhs.is_zero() == Flag::Raised {
        return Err(FactMiss::Inapplicable);
    }
    let (q_limbs, r_limbs) = div_rem_mag(&lhs.limbs, &rhs.limbs);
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
pub(super) fn floor_mod(lhs: &BigInt, rhs: &BigInt) -> Result<BigInt, FactMiss> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    if rhs.is_zero() == Flag::Raised {
        return Err(FactMiss::Inapplicable);
    }
    let (_, r_limbs) = div_rem_mag(&lhs.limbs, &rhs.limbs);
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
pub(super) fn true_div_f64(lhs: &BigInt, rhs: &BigInt) -> Result<f64, FactMiss> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    if rhs.is_zero() == Flag::Raised {
        return Err(FactMiss::Inapplicable);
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
    let (num, den): (Cow<'_, [u32]>, Cow<'_, [u32]>) = if bit_diff <= 54_i32 {
        let shift = u32::try_from(54_i32 - bit_diff).unwrap_or(0_u32);
        (
            Cow::Owned(shl_mag(&lhs.limbs, shift, MAX_LIMBS + 68_usize)?),
            Cow::Borrowed(&rhs.limbs),
        )
    } else {
        let shift = u32::try_from(bit_diff - 54_i32).unwrap_or(0_u32);
        (
            Cow::Borrowed(&lhs.limbs),
            Cow::Owned(shl_mag(&rhs.limbs, shift, MAX_LIMBS + 68_usize)?),
        )
    };
    let (q_limbs, r_limbs) = div_rem_mag(&num, &den);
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
        return Err(FactMiss::Overflow);
    }
    let exp_bits = u64::try_from(exp + 1023_i32).unwrap_or(0_u64);
    let mantissa = sig53 & ((1_u64 << 52_u32) - 1_u64);
    Ok(make_f64(out_sign, exp_bits, mantissa))
}

/// Maximum buffer capacity required for intermediate bounded binary-squaring products.
const POW_BUF_LIMBS: usize = MAX_LIMBS + 4_usize;

/// Preallocated zero-allocation-in-loop workspace for bounded binary exponentiation.
struct PowWorkspace {
    /// Accumulated magnitude buffer (active prefix is `..acc_len`).
    acc: Vec<u32>,
    /// Active normalized limb count in `acc`.
    acc_len: usize,
    /// Repeatedly squared base magnitude buffer (active prefix is `..base_len`).
    base: Vec<u32>,
    /// Active normalized limb count in `base`.
    base_len: usize,
    /// Scratch product buffer swapped with `acc` or `base` after each multiplication.
    scratch: Vec<u32>,
}

impl PowWorkspace {
    /// Allocate fixed-size limb workspaces initialized to `acc = 1`, `base = |lhs|`.
    fn new(lhs_limbs: &[u32]) -> Self {
        let mut acc = vec![0_u32; POW_BUF_LIMBS];
        if let Some(first) = acc.first_mut() {
            *first = 1_u32;
        }
        let mut base = vec![0_u32; POW_BUF_LIMBS];
        let base_len = lhs_limbs.len();
        if let Some(dest) = base.get_mut(..base_len) {
            dest.copy_from_slice(lhs_limbs);
        }
        Self {
            acc,
            acc_len: 1_usize,
            base,
            base_len,
            scratch: vec![0_u32; POW_BUF_LIMBS],
        }
    }

    /// Multiply `acc` by `base` in place using `self.scratch` without heap allocation.
    fn mul_acc_by_base(&mut self) -> Result<(), FactMiss> {
        let Some(lhs) = self.acc.get(..self.acc_len) else {
            return Err(FactMiss::Overflow);
        };
        let Some(rhs) = self.base.get(..self.base_len) else {
            return Err(FactMiss::Overflow);
        };
        if mag_bit_len(lhs).saturating_add(mag_bit_len(rhs)) > MAX_BITS.saturating_add(32_u32) {
            return Err(FactMiss::Overflow);
        }
        let needed = lhs.len().saturating_add(rhs.len());
        let Some(dst) = self.scratch.get_mut(..needed) else {
            return Err(FactMiss::Overflow);
        };
        dst.fill(0_u32);
        let mut accum = MulSlice(dst);
        for (idx, &a_limb) in lhs.iter().enumerate() {
            accum.add_scaled(idx, u64::from(a_limb), rhs);
        }
        let mut new_len = 0_usize;
        for (idx, &limb) in self.scratch.iter().take(needed).enumerate() {
            if limb != 0_u32 {
                new_len = idx + 1_usize;
            }
        }
        if new_len > MAX_LIMBS {
            return Err(FactMiss::Overflow);
        }
        core::mem::swap(&mut self.acc, &mut self.scratch);
        self.acc_len = new_len;
        Ok(())
    }

    /// Square `base` in place using `self.scratch` without heap allocation.
    fn square_base(&mut self) -> Result<(), FactMiss> {
        let Some(src) = self.base.get(..self.base_len) else {
            return Err(FactMiss::Overflow);
        };
        if mag_bit_len(src).saturating_mul(2_u32) > MAX_BITS.saturating_add(32_u32) {
            return Err(FactMiss::Overflow);
        }
        let needed = src.len().saturating_mul(2_usize);
        let Some(dst) = self.scratch.get_mut(..needed) else {
            return Err(FactMiss::Overflow);
        };
        dst.fill(0_u32);
        let mut accum = MulSlice(dst);
        for (idx, &a_limb) in src.iter().enumerate() {
            accum.add_scaled(idx, u64::from(a_limb), src);
        }
        let mut new_len = 0_usize;
        for (idx, &limb) in self.scratch.iter().take(needed).enumerate() {
            if limb != 0_u32 {
                new_len = idx + 1_usize;
            }
        }
        if new_len > MAX_LIMBS {
            return Err(FactMiss::Overflow);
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
pub(super) fn pow(lhs: &BigInt, rhs: &BigInt) -> Result<IntPowValue, FactMiss> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    if rhs.is_zero() == Flag::Raised {
        return Ok(IntPowValue::Int(BigInt::from_u64(1_u64)));
    }
    if rhs.sign == IntSign::Negative {
        if lhs.is_zero() == Flag::Raised {
            return Err(FactMiss::Inapplicable);
        }
        let base = lhs.to_f64()?;
        let exp = rhs.to_f64()?;
        let res = base.powf(exp);
        if !res.is_finite() {
            return Err(FactMiss::Overflow);
        }
        return Ok(IntPowValue::Float(res));
    }
    if lhs.is_zero() == Flag::Raised {
        return Ok(IntPowValue::Int(BigInt::zero()));
    }
    if lhs.limbs.as_slice() == [1_u32] {
        if lhs.sign == IntSign::NonNegative {
            return Ok(IntPowValue::Int(BigInt::from_u64(1_u64)));
        }
        let odd = (rhs.limbs.first().copied().unwrap_or(0_u32) & 1_u32) == 1_u32;
        let val = if odd {
            negate(BigInt::from_u64(1_u64))
        } else {
            BigInt::from_u64(1_u64)
        };
        return Ok(IntPowValue::Int(val));
    }
    let mut exp = rhs.as_u32()?;
    if exp > MAX_BITS {
        return Err(FactMiss::Overflow);
    }
    let out_sign = if lhs.sign == IntSign::Negative && (exp & 1_u32) == 1_u32 {
        IntSign::Negative
    } else {
        IntSign::NonNegative
    };
    let mut workspace = PowWorkspace::new(&lhs.limbs);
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
pub(super) fn shl(lhs: &BigInt, rhs: &BigInt) -> Result<BigInt, FactMiss> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    if rhs.sign == IntSign::Negative {
        return Err(FactMiss::Inapplicable);
    }
    if lhs.is_zero() == Flag::Raised {
        return Ok(BigInt::zero());
    }
    let shift = rhs.as_u32()?;
    if shift > MAX_BITS {
        return Err(FactMiss::Overflow);
    }
    let limbs = shl_mag(&lhs.limbs, shift, MAX_LIMBS)?;
    Ok(BigInt::from_parts(lhs.sign, limbs))
}

/// Exact Python arithmetic right shift (`lhs >> rhs`).
pub(super) fn shr(lhs: &BigInt, rhs: &BigInt) -> Result<BigInt, FactMiss> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    if rhs.sign == IntSign::Negative {
        return Err(FactMiss::Inapplicable);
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
    let mag_minus_one = sub_mag(&lhs.limbs, &[1_u32]);
    let shifted = shr_mag(&mag_minus_one, shift);
    let mag = add_mag(&shifted, &[1_u32], MAX_LIMBS)?;
    Ok(BigInt::from_parts(IntSign::Negative, mag))
}

/// Exact infinite two's-complement Python bitwise operation (`&`, `|`, `^`).
pub(super) fn bitop(lhs: &BigInt, rhs: &BigInt, op: BitOp) -> Result<BigInt, FactMiss> {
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

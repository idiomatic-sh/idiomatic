//! Exact arithmetic, division, exponentiation, shift, and bitwise operations for [`BigInt`].

use super::facts_bigint::{
    self, BigInt, BigIntError, BitCount, BitOp, FloatExpBits, FloatMantissa, FloatVal, IntSign,
    Limb, LimbCount, MAX_ARITH_BITS, MAX_ARITH_LIMBS, MAX_QUADRATIC_BITS, MAX_QUADRATIC_LIMBS,
    WideWord,
};
use core::cmp::Ordering;
use ryo_language::Flag;
use std::borrow::Cow;

/// Signed bit-length difference (`bit_len(lhs) - bit_len(rhs)`) for true division.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct SignedBitDiff(i32);

/// Quotient and remainder limb vectors produced by unsigned long division.
struct DivRemMag {
    /// Normalized little-endian quotient limbs.
    quot: Vec<Limb>,
    /// Normalized little-endian remainder limbs.
    rem: Vec<Limb>,
}

/// Infinite-width two's-complement word slice paired with its sign-extension word (`0` or `u64::MAX`).
struct TwosComplement {
    /// Little-endian two's-complement words.
    words: Vec<Limb>,
    /// Sign-extension word (`0` for non-negative, `u64::MAX` for negative).
    sign_word: Limb,
}

/// Scaled numerator/denominator slices for `CPython` `long_true_divide`.
struct ScaledDivPair<'a> {
    /// Scaled numerator magnitude limbs.
    num: Cow<'a, [Limb]>,
    /// Scaled denominator magnitude limbs.
    den: Cow<'a, [Limb]>,
}

/// Combine two signs under multiplication/division rules (`+` if equal, `-` otherwise).
#[inline]
const fn product_sign(lhs: IntSign, rhs: IntSign) -> IntSign {
    match (lhs, rhs) {
        (IntSign::NonNegative, IntSign::NonNegative) | (IntSign::Negative, IntSign::Negative) => {
            IntSign::NonNegative
        }
        (IntSign::NonNegative, IntSign::Negative) | (IntSign::Negative, IntSign::NonNegative) => {
            IntSign::Negative
        }
    }
}

/// Construct signed IEEE-754 zero (`+0.0` or `-0.0`).
#[inline]
fn zero_f64(sign: IntSign) -> FloatVal {
    facts_bigint::make_f64(sign, FloatExpBits(0_u64), FloatMantissa(0_u64))
}

/// Add two unsigned magnitudes, enforcing `max_limbs`.
fn add_mag(lhs: &[Limb], rhs: &[Limb], max_limbs: LimbCount) -> Result<Vec<Limb>, BigIntError> {
    let len = lhs.len().max(rhs.len());
    let mut out = Vec::with_capacity(len.saturating_add(1_usize));
    let mut carry = 0_u128;
    for idx in 0_usize..len {
        let pos = LimbCount(idx);
        let lhs_w = u128::from(facts_bigint::limb_at(lhs, pos).0);
        let rhs_w = u128::from(facts_bigint::limb_at(rhs, pos).0);
        let sum = WideWord(lhs_w + rhs_w + carry);
        out.push(facts_bigint::low_u64(sum));
        carry = u128::from(facts_bigint::high_u64(sum).0);
    }
    if carry > 0_u128 {
        out.push(facts_bigint::low_u64(WideWord(carry)));
    }
    let out = facts_bigint::trimmed_limbs(out);
    if out.len() > max_limbs.0 {
        return Err(BigIntError::LimitExceeded);
    }
    Ok(out)
}

/// Subtract `rhs` from `lhs` assuming `lhs >= rhs`.
fn sub_mag(lhs: &[Limb], rhs: &[Limb]) -> Vec<Limb> {
    let mut out = Vec::with_capacity(lhs.len());
    let mut borrow = 0_u128;
    for (idx, &a_limb) in lhs.iter().enumerate() {
        let lhs_val = u128::from(a_limb.0);
        let rhs_val = u128::from(facts_bigint::limb_at(rhs, LimbCount(idx)).0) + borrow;
        if lhs_val >= rhs_val {
            out.push(facts_bigint::low_u64(WideWord(lhs_val - rhs_val)));
            borrow = 0_u128;
        } else {
            out.push(facts_bigint::low_u64(WideWord(
                (1_u128 << 64_u32) + lhs_val - rhs_val,
            )));
            borrow = 1_u128;
        }
    }
    facts_bigint::trimmed_limbs(out)
}

/// Schoolbook product accumulator writing scaled limb rows into a caller-owned slice.
pub(super) struct SchoolbookProduct<'buf> {
    /// Destination limb slice (zeroed before accumulation).
    pub(super) dst: &'buf mut [Limb],
    /// Highest non-zero limb count observed so far.
    pub(super) active_len: LimbCount,
}

impl SchoolbookProduct<'_> {
    /// Accumulate `factor * rhs` into `self.dst[offset..]`.
    fn add_scaled(&mut self, offset: LimbCount, factor: WideWord, rhs: &[Limb]) {
        let mut carry = 0_u128;
        for (idx, &b_limb) in rhs.iter().enumerate() {
            let slot = offset.0 + idx;
            let cur = u128::from(facts_bigint::limb_at(self.dst, LimbCount(slot)).0);
            let prod = WideWord(factor.0 * u128::from(b_limb.0) + cur + carry);
            let lo = facts_bigint::low_u64(prod);
            if let Some(dest) = self.dst.get_mut(slot) {
                *dest = lo;
            }
            if lo.0 != 0_u64 && slot + 1_usize > self.active_len.0 {
                self.active_len = LimbCount(slot + 1_usize);
            }
            carry = u128::from(facts_bigint::high_u64(prod).0);
        }
        let tail_slot = offset.0 + rhs.len();
        if let Some(dest) = self.dst.get_mut(tail_slot) {
            let updated = facts_bigint::low_u64(WideWord(u128::from(dest.0) + carry));
            *dest = updated;
            if updated.0 != 0_u64 && tail_slot + 1_usize > self.active_len.0 {
                self.active_len = LimbCount(tail_slot + 1_usize);
            }
        }
    }

    /// Zero `self.dst`, compute `lhs * rhs` into it, and enforce [`MAX_QUADRATIC_LIMBS`].
    pub(super) fn multiply(
        &mut self,
        lhs: &[Limb],
        rhs: &[Limb],
    ) -> Result<LimbCount, BigIntError> {
        self.dst.fill(Limb(0_u64));
        self.active_len = LimbCount(0_usize);
        for (idx, &a_limb) in lhs.iter().enumerate() {
            self.add_scaled(LimbCount(idx), WideWord(u128::from(a_limb.0)), rhs);
        }
        if self.active_len.0 > MAX_QUADRATIC_LIMBS {
            return Err(BigIntError::LimitExceeded);
        }
        Ok(self.active_len)
    }
}

/// Multiply two unsigned magnitudes, enforcing [`MAX_QUADRATIC_LIMBS`].
fn mul_mag(lhs: &[Limb], rhs: &[Limb]) -> Result<Vec<Limb>, BigIntError> {
    if lhs.is_empty() || rhs.is_empty() {
        return Ok(Vec::new());
    }
    let est_bits = facts_bigint::mag_bit_len(lhs)
        .0
        .saturating_add(facts_bigint::mag_bit_len(rhs).0);
    if est_bits > MAX_QUADRATIC_BITS.saturating_add(64_u32) {
        return Err(BigIntError::LimitExceeded);
    }
    let mut out = vec![Limb(0_u64); lhs.len().saturating_add(rhs.len())];
    let mut accum = SchoolbookProduct {
        dst: &mut out,
        active_len: LimbCount(0_usize),
    };
    let active = accum.multiply(lhs, rhs)?;
    out.truncate(active.0);
    Ok(facts_bigint::trimmed_limbs(out))
}

/// In-place remainder register for binary long division.
struct RemAccum {
    /// Little-endian normalized remainder limbs.
    limbs: Vec<Limb>,
}

impl RemAccum {
    /// Shift the remainder left by 1 bit and insert `bit` at bit 0.
    fn shl1_insert_bit(&mut self, bit: Limb) {
        let mut carry = bit.0;
        for limb in &mut self.limbs {
            let next_carry = limb.0 >> 63_u32;
            limb.0 = (limb.0 << 1_u32) | carry;
            carry = next_carry;
        }
        if carry != 0_u64 {
            self.limbs.push(Limb(carry));
        }
    }

    /// Subtract `rhs` from `self` in place assuming `self >= rhs`.
    fn sub_in_place(&mut self, rhs: &[Limb]) {
        let mut borrow = 0_u128;
        for (idx, slot) in self.limbs.iter_mut().enumerate() {
            let lhs_val = u128::from(slot.0);
            let rhs_val = u128::from(facts_bigint::limb_at(rhs, LimbCount(idx)).0) + borrow;
            if lhs_val >= rhs_val {
                *slot = facts_bigint::low_u64(WideWord(lhs_val - rhs_val));
                borrow = 0_u128;
            } else {
                *slot = facts_bigint::low_u64(WideWord((1_u128 << 64_u32) + lhs_val - rhs_val));
                borrow = 1_u128;
            }
        }
        while self.limbs.last() == Some(&Limb(0_u64)) {
            let popped = self.limbs.pop();
            debug_assert_eq!(popped, Some(Limb(0_u64)), "trailing zero limb popped");
        }
    }
}

/// Exact unsigned division returning [`DivRemMag`] for non-zero `rhs`.
fn div_rem_mag(lhs: &[Limb], rhs: &[Limb]) -> Result<DivRemMag, BigIntError> {
    match facts_bigint::cmp_mag(lhs, rhs) {
        Ordering::Less => {
            return Ok(DivRemMag {
                quot: Vec::new(),
                rem: lhs.to_vec(),
            });
        }
        Ordering::Equal => {
            return Ok(DivRemMag {
                quot: vec![Limb(1_u64)],
                rem: Vec::new(),
            });
        }
        Ordering::Greater => {}
    }
    if lhs.len() <= 2_usize && rhs.len() <= 2_usize {
        let lhs_u = facts_bigint::mag_to_u128(lhs).0;
        let rhs_u = facts_bigint::mag_to_u128(rhs).0;
        return Ok(DivRemMag {
            quot: facts_bigint::u128_to_mag(WideWord(lhs_u / rhs_u)),
            rem: facts_bigint::u128_to_mag(WideWord(lhs_u % rhs_u)),
        });
    }
    if lhs.len() > MAX_QUADRATIC_LIMBS || rhs.len() > MAX_QUADRATIC_LIMBS {
        return Err(BigIntError::LimitExceeded);
    }
    let total_bits = facts_bigint::mag_bit_len(lhs).0;
    let Ok(q_words) = usize::try_from(total_bits.div_ceil(64_u32)) else {
        return Err(BigIntError::LimitExceeded);
    };
    let mut quot = vec![Limb(0_u64); q_words];
    let mut rem = RemAccum {
        limbs: Vec::with_capacity(rhs.len().saturating_add(1_usize)),
    };
    for bit_idx in (0_u32..total_bits).rev() {
        rem.shl1_insert_bit(facts_bigint::mag_bit(lhs, BitCount(bit_idx)));
        if facts_bigint::cmp_mag(&rem.limbs, rhs) != Ordering::Less {
            rem.sub_in_place(rhs);
            let Ok(word) = usize::try_from(bit_idx >> 6_u32) else {
                return Err(BigIntError::LimitExceeded);
            };
            if let Some(slot) = quot.get_mut(word) {
                slot.0 |= 1_u64 << (bit_idx & 63_u32);
            }
        }
    }
    Ok(DivRemMag {
        quot: facts_bigint::trimmed_limbs(quot),
        rem: facts_bigint::trimmed_limbs(rem.limbs),
    })
}

/// Convert signed `BigInt` into two's-complement padded words of length `width`.
fn to_twos_complement(val: &BigInt, width: LimbCount) -> TwosComplement {
    let mut words = vec![Limb(0_u64); width.0];
    if val.sign == IntSign::NonNegative {
        for (idx, &limb) in val.limbs.iter().enumerate() {
            if let Some(dest) = words.get_mut(idx) {
                *dest = limb;
            }
        }
        return TwosComplement {
            words,
            sign_word: Limb(0_u64),
        };
    }
    let mut carry = 1_u128;
    for (idx, dest) in words.iter_mut().enumerate() {
        let sum =
            WideWord(u128::from(!facts_bigint::limb_at(&val.limbs, LimbCount(idx)).0) + carry);
        *dest = facts_bigint::low_u64(sum);
        carry = u128::from(facts_bigint::high_u64(sum).0);
    }
    TwosComplement {
        words,
        sign_word: Limb(u64::MAX),
    }
}

/// Convert two's-complement words plus `sign_word` (`0` or `u64::MAX`) back to a [`BigInt`].
fn from_twos_complement(mut words: Vec<Limb>, sign_word: Limb) -> Result<BigInt, BigIntError> {
    if sign_word.0 == 0_u64 {
        let words = facts_bigint::trimmed_limbs(words);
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
        let sum = WideWord(u128::from(!slot.0) + carry);
        *slot = facts_bigint::low_u64(sum);
        carry = u128::from(facts_bigint::high_u64(sum).0);
    }
    if carry > 0_u128 {
        words.push(facts_bigint::low_u64(WideWord(carry)));
    }
    let words = facts_bigint::trimmed_limbs(words);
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
pub(super) const fn check_arith_bounds(val: &BigInt) -> Result<(), BigIntError> {
    if val.limbs.len() > MAX_ARITH_LIMBS {
        return Err(BigIntError::LimitExceeded);
    }
    Ok(())
}

/// Bitwise inversion (`~val == -(val + 1)`).
pub(super) fn bitnot(val: &BigInt) -> Result<BigInt, BigIntError> {
    check_arith_bounds(val)?;
    Ok(negate(add(val, &BigInt::from_limb(Limb(1_u64)))?))
}

/// Exact integer addition (`lhs + rhs`).
pub(super) fn add(lhs: &BigInt, rhs: &BigInt) -> Result<BigInt, BigIntError> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    if lhs.sign == rhs.sign {
        let limbs = add_mag(&lhs.limbs, &rhs.limbs, LimbCount(MAX_ARITH_LIMBS))?;
        return Ok(BigInt::from_parts(lhs.sign, limbs));
    }
    match facts_bigint::cmp_mag(&lhs.limbs, &rhs.limbs) {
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
    Ok(BigInt::from_parts(product_sign(lhs.sign, rhs.sign), limbs))
}

/// Exact Python floor division (`lhs // rhs`).
pub(super) fn floor_div(lhs: &BigInt, rhs: &BigInt) -> Result<BigInt, BigIntError> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    if rhs.is_zero() == Flag::Raised {
        return Err(BigIntError::DomainError);
    }
    let div_rem = div_rem_mag(&lhs.limbs, &rhs.limbs)?;
    let quot = BigInt::from_parts(product_sign(lhs.sign, rhs.sign), div_rem.quot);
    if !div_rem.rem.is_empty() && lhs.sign != rhs.sign {
        sub(&quot, &BigInt::from_limb(Limb(1_u64)))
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
    let div_rem = div_rem_mag(&lhs.limbs, &rhs.limbs)?;
    if div_rem.rem.is_empty() {
        return Ok(BigInt::zero());
    }
    let rem = BigInt::from_parts(lhs.sign, div_rem.rem);
    if lhs.sign == rhs.sign {
        Ok(rem)
    } else {
        add(&rem, rhs)
    }
}

/// Sticky remainder state from exact integer division when rounding into IEEE-754 `f64`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StickyRemainder {
    /// Division had zero remainder.
    Exact,
    /// Division had a non-zero remainder affecting round-to-nearest-even ties.
    NonZero,
}

/// Round `quot` right-shifted by `shift` bits using round-to-nearest-even with `sticky_rem`.
#[inline]
fn round_shifted_sig(quot: Limb, shift: BitCount, sticky_rem: StickyRemainder) -> Limb {
    let sig = quot.0 >> shift.0;
    let round_bit = (quot.0 >> (shift.0 - 1_u32)) & 1_u64;
    let low_mask = (1_u64 << (shift.0 - 1_u32)) - 1_u64;
    let sticky = (quot.0 & low_mask) != 0_u64 || sticky_rem == StickyRemainder::NonZero;
    if round_bit == 1_u64 && (sticky || (sig & 1_u64) == 1_u64) {
        Limb(sig + 1_u64)
    } else {
        Limb(sig)
    }
}

/// Round scaled integer quotient bits and sticky remainder into IEEE-754 `f64`.
fn round_true_div_f64(
    out_sign: IntSign,
    quot: Limb,
    bit_diff: SignedBitDiff,
    sticky_rem: StickyRemainder,
) -> Result<FloatVal, BigIntError> {
    let q_bits = 64_u32 - quot.0.leading_zeros();
    let extra = q_bits.saturating_sub(53_u32);
    let Ok(q_exp) = i32::try_from(q_bits.saturating_sub(1_u32)) else {
        return Err(BigIntError::LimitExceeded);
    };
    let mut exp = bit_diff.0 - 54_i32 + q_exp;
    if exp < -1075_i32 {
        return Ok(zero_f64(out_sign));
    }
    if exp < -1022_i32 {
        let Ok(sub_extra) = u32::try_from(-1022_i32 - exp) else {
            return Err(BigIntError::LimitExceeded);
        };
        let sig = round_shifted_sig(quot, BitCount(extra + sub_extra), sticky_rem).0;
        let (eb, mant) = if sig == (1_u64 << 52_u32) {
            (FloatExpBits(1_u64), FloatMantissa(0_u64))
        } else {
            (FloatExpBits(0_u64), FloatMantissa(sig))
        };
        return Ok(facts_bigint::make_f64(out_sign, eb, mant));
    }
    let mut sig53 = round_shifted_sig(quot, BitCount(extra), sticky_rem).0;
    if sig53 == (1_u64 << 53_u32) {
        sig53 >>= 1_u32;
        exp += 1_i32;
    }
    if exp > 1023_i32 {
        return Err(BigIntError::FloatOverflow);
    }
    let Ok(exp_bits) = u64::try_from(exp + 1023_i32) else {
        return Err(BigIntError::FloatOverflow);
    };
    Ok(facts_bigint::make_f64(
        out_sign,
        FloatExpBits(exp_bits),
        FloatMantissa(sig53 & ((1_u64 << 52_u32) - 1_u64)),
    ))
}

/// Exact Python true division (`lhs / rhs`) matching `CPython` `long_true_divide`.
pub(super) fn true_div_f64(lhs: &BigInt, rhs: &BigInt) -> Result<FloatVal, BigIntError> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    if rhs.is_zero() == Flag::Raised {
        return Err(BigIntError::DomainError);
    }
    let out_sign = product_sign(lhs.sign, rhs.sign);
    if lhs.is_zero() == Flag::Raised {
        return Ok(zero_f64(out_sign));
    }
    let ab = facts_bigint::mag_bit_len(&lhs.limbs).0;
    let bb = facts_bigint::mag_bit_len(&rhs.limbs).0;
    if ab <= 53_u32 && bb <= 53_u32 {
        return Ok(FloatVal(lhs.to_f64()?.0 / rhs.to_f64()?.0));
    }
    let (Ok(ab_i), Ok(bb_i)) = (i32::try_from(ab), i32::try_from(bb)) else {
        return Err(BigIntError::LimitExceeded);
    };
    let bit_diff = ab_i - bb_i;
    if bit_diff > 1025_i32 {
        return Err(BigIntError::FloatOverflow);
    }
    if bit_diff < -1076_i32 {
        return Ok(zero_f64(out_sign));
    }
    let scale_limit = LimbCount(MAX_QUADRATIC_LIMBS + 34_usize);
    let scaled = if bit_diff <= 54_i32 {
        let Ok(shift) = u32::try_from(54_i32 - bit_diff) else {
            return Err(BigIntError::LimitExceeded);
        };
        ScaledDivPair {
            num: Cow::Owned(facts_bigint::shl_mag(
                &lhs.limbs,
                BitCount(shift),
                scale_limit,
            )?),
            den: Cow::Borrowed(&rhs.limbs),
        }
    } else {
        let Ok(shift) = u32::try_from(bit_diff - 54_i32) else {
            return Err(BigIntError::LimitExceeded);
        };
        ScaledDivPair {
            num: Cow::Borrowed(&lhs.limbs),
            den: Cow::Owned(facts_bigint::shl_mag(
                &rhs.limbs,
                BitCount(shift),
                scale_limit,
            )?),
        }
    };
    let div_rem = div_rem_mag(&scaled.num, &scaled.den)?;
    let quot = facts_bigint::mag_bits_from(&div_rem.quot, BitCount(0_u32));
    let sticky_rem = if div_rem.rem.is_empty() {
        StickyRemainder::Exact
    } else {
        StickyRemainder::NonZero
    };
    round_true_div_f64(out_sign, quot, SignedBitDiff(bit_diff), sticky_rem)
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
    let shift = rhs.as_bit_count()?;
    if shift.0 >= MAX_ARITH_BITS {
        return Err(BigIntError::LimitExceeded);
    }
    let limbs = facts_bigint::shl_mag(&lhs.limbs, shift, LimbCount(MAX_ARITH_LIMBS))?;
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
    let Ok(shift) = rhs.as_bit_count() else {
        return Ok(match lhs.sign {
            IntSign::NonNegative => BigInt::zero(),
            IntSign::Negative => negate(BigInt::from_limb(Limb(1_u64))),
        });
    };
    if lhs.sign == IntSign::NonNegative {
        return Ok(BigInt::from_parts(
            IntSign::NonNegative,
            facts_bigint::shr_mag(&lhs.limbs, shift),
        ));
    }
    let shifted = facts_bigint::shr_mag(&sub_mag(&lhs.limbs, &[Limb(1_u64)]), shift);
    let mag = add_mag(&shifted, &[Limb(1_u64)], LimbCount(MAX_ARITH_LIMBS))?;
    Ok(BigInt::from_parts(IntSign::Negative, mag))
}

/// Exact infinite two's-complement Python bitwise operation (`&`, `|`, `^`).
pub(super) fn bitop(lhs: &BigInt, rhs: &BigInt, op: BitOp) -> Result<BigInt, BigIntError> {
    check_arith_bounds(lhs)?;
    check_arith_bounds(rhs)?;
    let width = LimbCount(lhs.limbs.len().max(rhs.limbs.len()).saturating_add(1_usize));
    let lhs_tc = to_twos_complement(lhs, width);
    let rhs_tc = to_twos_complement(rhs, width);
    let mut out = Vec::with_capacity(width.0);
    for (&lhs_w, &rhs_w) in lhs_tc.words.iter().zip(&rhs_tc.words) {
        out.push(Limb(match op {
            BitOp::And => lhs_w.0 & rhs_w.0,
            BitOp::Or => lhs_w.0 | rhs_w.0,
            BitOp::Xor => lhs_w.0 ^ rhs_w.0,
        }));
    }
    let out_sign = Limb(match op {
        BitOp::And => lhs_tc.sign_word.0 & rhs_tc.sign_word.0,
        BitOp::Or => lhs_tc.sign_word.0 | rhs_tc.sign_word.0,
        BitOp::Xor => lhs_tc.sign_word.0 ^ rhs_tc.sign_word.0,
    });
    from_twos_complement(out, out_sign)
}

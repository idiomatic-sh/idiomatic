//! Bounded exact Python exponentiation (`lhs ** rhs`) for [`BigInt`].

use super::facts_bigint::{
    self, BigInt, BigIntError, BitCount, FloatVal, IntPowValue, IntSign, Limb, LimbCount,
    MAX_ARITH_BITS, MAX_ARITH_LIMBS, MAX_QUADRATIC_BITS, MAX_QUADRATIC_LIMBS,
};
use super::facts_bigint_ops::{self, SchoolbookProduct};
use ryo_language::Flag;

/// Classification of whether an unsigned magnitude is an exact power of two (`2^k`).
enum Pow2Base {
    /// Exact power of two `2^shift`.
    PowerOfTwo(BitCount),
    /// Not a power of two.
    General,
}

/// Detect whether normalized non-empty `limbs` equals `2^k` for some `k`.
fn classify_pow2_base(limbs: &[Limb]) -> Pow2Base {
    let Some((&top, lower)) = limbs.split_last() else {
        return Pow2Base::General;
    };
    if !top.0.is_power_of_two() || lower.iter().any(|&limb| limb.0 != 0_u64) {
        return Pow2Base::General;
    }
    let Ok(lower_words) = u32::try_from(lower.len()) else {
        return Pow2Base::General;
    };
    let low_bits = lower_words.saturating_mul(64_u32);
    Pow2Base::PowerOfTwo(BitCount(low_bits.saturating_add(top.0.trailing_zeros())))
}

/// Multiplication step executed inside [`PowWorkspace`].
#[derive(Clone, Copy)]
enum PowStep {
    /// Multiply `acc = acc * base`.
    MulAccByBase,
    /// Square `base = base * base`.
    SquareBase,
}

/// Preallocated zero-allocation-in-loop workspace for bounded binary exponentiation.
struct PowWorkspace {
    /// Accumulated magnitude buffer (active prefix is `..acc_len`).
    acc: Vec<Limb>,
    /// Active normalized limb count in `acc`.
    acc_len: LimbCount,
    /// Repeatedly squared base magnitude buffer (active prefix is `..base_len`).
    base: Vec<Limb>,
    /// Active normalized limb count in `base`.
    base_len: LimbCount,
    /// Scratch product buffer swapped with `acc` or `base` after each multiplication.
    scratch: Vec<Limb>,
}

impl PowWorkspace {
    /// Allocate right-sized limb workspaces initialized to `acc = 1`, `base = |lhs|`.
    fn new(lhs_limbs: &[Limb], buf_limbs: LimbCount) -> Self {
        let mut acc = vec![Limb(0_u64); buf_limbs.0];
        if let Some(first) = acc.first_mut() {
            *first = Limb(1_u64);
        }
        let mut base = vec![Limb(0_u64); buf_limbs.0];
        let base_len = lhs_limbs.len();
        if let Some(dest) = base.get_mut(..base_len) {
            dest.copy_from_slice(lhs_limbs);
        }
        Self {
            acc,
            acc_len: LimbCount(1_usize),
            base,
            base_len: LimbCount(base_len),
            scratch: vec![Limb(0_u64); buf_limbs.0],
        }
    }

    /// Execute one in-place multiplication or squaring step using `self.scratch` without allocation.
    fn mul_step(&mut self, step: PowStep) -> Result<(), BigIntError> {
        let (lhs, rhs) = match step {
            PowStep::MulAccByBase => (
                self.acc.get(..self.acc_len.0),
                self.base.get(..self.base_len.0),
            ),
            PowStep::SquareBase => (
                self.base.get(..self.base_len.0),
                self.base.get(..self.base_len.0),
            ),
        };
        let (Some(lhs), Some(rhs)) = (lhs, rhs) else {
            return Err(BigIntError::LimitExceeded);
        };
        let est_bits = facts_bigint::mag_bit_len(lhs)
            .0
            .saturating_add(facts_bigint::mag_bit_len(rhs).0);
        if est_bits > MAX_QUADRATIC_BITS.saturating_add(64_u32) {
            return Err(BigIntError::LimitExceeded);
        }
        let needed = lhs.len().saturating_add(rhs.len());
        let Some(dst) = self.scratch.get_mut(..needed) else {
            return Err(BigIntError::LimitExceeded);
        };
        let mut accum = SchoolbookProduct {
            dst,
            active_len: LimbCount(0_usize),
        };
        let new_len = accum.multiply(lhs, rhs)?;
        match step {
            PowStep::MulAccByBase => {
                core::mem::swap(&mut self.acc, &mut self.scratch);
                self.acc_len = new_len;
            }
            PowStep::SquareBase => {
                core::mem::swap(&mut self.base, &mut self.scratch);
                self.base_len = new_len;
            }
        }
        Ok(())
    }

    /// Consume the workspace into a normalized [`BigInt`] with `sign`.
    fn into_bigint(mut self, sign: IntSign) -> BigInt {
        self.acc.truncate(self.acc_len.0);
        self.acc.shrink_to_fit();
        BigInt::from_parts(sign, self.acc)
    }
}

/// Bounded exact Python exponentiation (`lhs ** rhs`).
pub(super) fn pow(lhs: &BigInt, rhs: &BigInt) -> Result<IntPowValue, BigIntError> {
    facts_bigint_ops::check_arith_bounds(lhs)?;
    facts_bigint_ops::check_arith_bounds(rhs)?;
    if rhs.is_zero() == Flag::Raised {
        return Ok(IntPowValue::Int(BigInt::from_limb(Limb(1_u64))));
    }
    if rhs.sign == IntSign::Negative {
        if lhs.is_zero() == Flag::Raised {
            return Err(BigIntError::DomainError);
        }
        let res = lhs.to_f64()?.0.powf(rhs.to_f64()?.0);
        if !res.is_finite() {
            return Err(BigIntError::FloatOverflow);
        }
        return Ok(IntPowValue::Float(FloatVal(res)));
    }
    if lhs.is_zero() == Flag::Raised {
        return Ok(IntPowValue::Int(BigInt::zero()));
    }
    if lhs.limbs.as_slice() == [Limb(1_u64)] {
        let odd = (facts_bigint::limb_at(&rhs.limbs, LimbCount(0_usize)).0 & 1_u64) == 1_u64;
        let one = BigInt::from_limb(Limb(1_u64));
        return Ok(IntPowValue::Int(if lhs.sign == IntSign::Negative && odd {
            facts_bigint_ops::negate(one)
        } else {
            one
        }));
    }
    let mut exp = rhs.as_bit_count()?.0;
    let out_sign = if lhs.sign == IntSign::Negative && (exp & 1_u32) == 1_u32 {
        IntSign::Negative
    } else {
        IntSign::NonNegative
    };
    if let Pow2Base::PowerOfTwo(base_shift) = classify_pow2_base(&lhs.limbs) {
        let total_shift = base_shift
            .0
            .checked_mul(exp)
            .ok_or(BigIntError::LimitExceeded)?;
        if total_shift >= MAX_ARITH_BITS {
            return Err(BigIntError::LimitExceeded);
        }
        let limbs = facts_bigint::shl_mag(
            &[Limb(1_u64)],
            BitCount(total_shift),
            LimbCount(MAX_ARITH_LIMBS),
        )?;
        return Ok(IntPowValue::Int(BigInt::from_parts(out_sign, limbs)));
    }
    let base_bits = facts_bigint::mag_bit_len(&lhs.limbs).0;
    if base_bits.saturating_sub(1_u32).saturating_mul(exp) >= MAX_QUADRATIC_BITS {
        return Err(BigIntError::LimitExceeded);
    }
    let max_bits = base_bits
        .saturating_mul(exp)
        .min(MAX_QUADRATIC_BITS.saturating_add(64_u32));
    let Ok(est_words) = usize::try_from(max_bits.div_ceil(64_u32)) else {
        return Err(BigIntError::LimitExceeded);
    };
    let buf_limbs = est_words
        .saturating_add(4_usize)
        .min(MAX_QUADRATIC_LIMBS.saturating_add(4_usize))
        .max(lhs.limbs.len().saturating_add(2_usize));
    let mut workspace = PowWorkspace::new(&lhs.limbs, LimbCount(buf_limbs));
    while exp > 0_u32 {
        if (exp & 1_u32) == 1_u32 {
            workspace.mul_step(PowStep::MulAccByBase)?;
        }
        exp >>= 1_u32;
        if exp > 0_u32 {
            workspace.mul_step(PowStep::SquareBase)?;
        }
    }
    Ok(IntPowValue::Int(workspace.into_bigint(out_sign)))
}

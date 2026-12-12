//! Normalize parser-provided numeric literals into exact, hashable constant-key numbers.

use super::interface::ConstantNumbers;
use crate::domain::constant_numbers::types::{Binary64, ExactInteger, FloatPayload, RealKey};
use core::cmp::Ordering;
use num_traits::ToPrimitive as _;

/// The first binary64 value outside the nonnegative `u64` normalization range.
const U64_LIMIT: Binary64 = Binary64(f64::from_bits(0x43f0_0000_0000_0000));

/// Match Python complex arithmetic's conversion of a real operand to binary64.
fn integer_as_float(value: ExactInteger) -> Binary64 {
    Binary64(value.0.to_f64().unwrap_or(f64::INFINITY))
}

/// The `constant_numbers` concept's implementation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ConstantNumbersService<'i, I> {
    /// The requested key pass's instruments, borrowed without cloning the worker.
    instruments: &'i I,
}
impl<'i, I> ConstantNumbersService<'i, I> {
    /// Bind the number normalizer to this key pass.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}
impl<I: ryo_language::Instruments> ConstantNumbers for ConstantNumbersService<'_, I> {
    fn float_key(&self, value: Binary64) -> RealKey {
        self.instruments.measure_leaf(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ConstantNumbersService.float_key)
            )),
            || {
                let raw = value.0;
                if raw.partial_cmp(&0.0_f64) == Some(Ordering::Equal) {
                    return RealKey::Integer(ExactInteger(0));
                }
                if raw.is_finite()
                    && raw.abs() < U64_LIMIT.0
                    && let Some(integer) = raw.to_i128()
                    && integer
                        .to_f64()
                        .is_some_and(|back| back.partial_cmp(&raw) == Some(Ordering::Equal))
                {
                    return RealKey::Integer(ExactInteger(integer));
                }
                RealKey::Float(FloatPayload(raw.to_bits()))
            },
        )
    }

    fn negate(&self, value: RealKey) -> Option<RealKey> {
        match value {
            RealKey::Integer(value) => value
                .0
                .checked_neg()
                .map(|negated| RealKey::Integer(ExactInteger(negated))),
            RealKey::Float(bits) => Some(RealKey::Float(FloatPayload(
                (-f64::from_bits(bits.0)).to_bits(),
            ))),
        }
    }

    fn to_float(&self, value: RealKey) -> Binary64 {
        match value {
            RealKey::Integer(value) => integer_as_float(value),
            RealKey::Float(bits) => Binary64(f64::from_bits(bits.0)),
        }
    }
}

impl std::ops::Neg for Binary64 {
    type Output = Self;
    fn neg(self) -> Self {
        Self(-self.0)
    }
}

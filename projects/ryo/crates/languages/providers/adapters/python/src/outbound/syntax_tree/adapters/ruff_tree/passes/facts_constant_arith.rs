//! Leaf literal evaluation and exact `CPython` unary/binary arithmetic for [`ConstVal`].

use super::super::constants::EMPTY_STR;
use super::super::types::TextScratch;
use super::facts_bigint::{self, BigInt, BigIntError, BitOp, FloatVal, IntPowValue, Limb};
use super::facts_bigint_ops;
use super::facts_bigint_pow;
use super::facts_constant_encode::{ComplexVal, ConstBytes, ConstText, ConstVal, EvalFailure};
use ruff_python_ast::{
    ExprFString, ExprRef, FStringPartRef, InterpolatedStringElement, Number, Operator, UnaryOp,
};
use ruff_text_size::Ranged as _;
use ryo_language::Flag;
use std::borrow::Cow;

/// Maximum byte length allowed for compile-time string/bytes `+` concatenation results.
const MAX_CONCAT_BYTES: usize = 4_096_usize;

/// Exact small integer exponent magnitude in `0..=100` for `CPython` `c_powu`.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct SmallExp(u32);

/// Quotient and remainder pair returned by `CPython` float `divmod`.
#[derive(Clone, Copy)]
struct FloatDivMod {
    /// Floor-divided quotient (`a // b`).
    floordiv: FloatVal,
    /// Floor-modulo remainder (`a % b`).
    rem: FloatVal,
}

/// Map a [`BigIntError`] into a structured [`EvalFailure`].
#[inline]
const fn map_bigint_err(err: BigIntError) -> EvalFailure {
    match err {
        BigIntError::InvalidLiteral => EvalFailure::NotConstant,
        BigIntError::DomainError | BigIntError::FloatOverflow => EvalFailure::RuntimeError,
        BigIntError::LimitExceeded => EvalFailure::LimitExceeded,
    }
}

/// Accumulator for pure constant f-string literal concatenation.
struct FStringBuf {
    /// Decoded literal characters accumulated across f-string parts.
    out: TextScratch,
}

impl FStringBuf {
    /// Append literal elements of one f-string part, rejecting any interpolation.
    fn push_elements(&mut self, elements: &[InterpolatedStringElement]) -> Result<(), EvalFailure> {
        for elt in elements {
            match elt {
                InterpolatedStringElement::Literal(lit) => self.out.0.push_str(lit.value.as_ref()),
                InterpolatedStringElement::Interpolation(_) => {
                    return Err(EvalFailure::NotConstant);
                }
            }
        }
        Ok(())
    }
}

/// Evaluate a pure `ExprFString` if and only if it contains zero interpolations.
fn eval_const_fstring(expr: &ExprFString) -> Result<ConstVal<'_>, EvalFailure> {
    let mut buf = FStringBuf {
        out: TextScratch(String::with_capacity(usize::from(expr.range().len()))),
    };
    for part in &expr.value {
        match part {
            FStringPartRef::Literal(lit) => buf.out.0.push_str(lit.value.as_ref()),
            FStringPartRef::FString(fstr) => buf.push_elements(&fstr.elements)?,
        }
    }
    Ok(ConstVal::Str(ConstText(Cow::Owned(buf.out.0))))
}

/// Evaluate a single leaf literal expression into a [`ConstVal`].
pub(super) fn eval_leaf_expr(expr: ExprRef<'_>) -> Result<ConstVal<'_>, EvalFailure> {
    match expr {
        ExprRef::NoneLiteral(_) => Ok(ConstVal::None),
        ExprRef::EllipsisLiteral(_) => Ok(ConstVal::Ellipsis),
        ExprRef::BooleanLiteral(lit) => Ok(ConstVal::Int(BigInt::from_limb(Limb(u64::from(
            u8::from(lit.value),
        ))))),
        ExprRef::NumberLiteral(lit) => match &lit.value {
            Number::Int(val) => Ok(ConstVal::Int(
                facts_bigint::parse_ruff_int(val).map_err(map_bigint_err)?,
            )),
            Number::Float(val) => Ok(ConstVal::Float(FloatVal(*val))),
            Number::Complex { real, imag } => Ok(ConstVal::Complex(ComplexVal {
                re: FloatVal(*real),
                im: FloatVal(*imag),
            })),
        },
        ExprRef::StringLiteral(lit) => {
            Ok(ConstVal::Str(ConstText(Cow::Borrowed(lit.value.to_str()))))
        }
        ExprRef::BytesLiteral(lit) => Ok(ConstVal::Bytes(ConstBytes(Cow::Owned(
            lit.value.bytes().collect(),
        )))),
        ExprRef::FString(fstr) => eval_const_fstring(fstr),
        ExprRef::UnaryOp(_)
        | ExprRef::BinOp(_)
        | ExprRef::Tuple(_)
        | ExprRef::BoolOp(_)
        | ExprRef::Named(_)
        | ExprRef::Lambda(_)
        | ExprRef::If(_)
        | ExprRef::Dict(_)
        | ExprRef::Set(_)
        | ExprRef::ListComp(_)
        | ExprRef::SetComp(_)
        | ExprRef::DictComp(_)
        | ExprRef::Generator(_)
        | ExprRef::Await(_)
        | ExprRef::Yield(_)
        | ExprRef::YieldFrom(_)
        | ExprRef::Compare(_)
        | ExprRef::Call(_)
        | ExprRef::TString(_)
        | ExprRef::Attribute(_)
        | ExprRef::Subscript(_)
        | ExprRef::Starred(_)
        | ExprRef::Name(_)
        | ExprRef::List(_)
        | ExprRef::Slice(_)
        | ExprRef::IpyEscapeCommand(_) => Err(EvalFailure::NotConstant),
    }
}

/// Truthiness of a pure Python constant value for unary `not` (`bool(NaN)` is `True` in Python).
fn const_truthy(val: &ConstVal<'_>) -> Flag {
    let truthy = match val {
        ConstVal::None => false,
        ConstVal::Ellipsis => true,
        ConstVal::Str(text) => !text.0.is_empty(),
        ConstVal::Bytes(raw) => !raw.0.is_empty(),
        ConstVal::Int(int_val) => int_val.is_zero() == Flag::Lowered,
        ConstVal::Float(flt) => flt.0 != 0.0_f64,
        ConstVal::Complex(complex) => complex.re.0 != 0.0_f64 || complex.im.0 != 0.0_f64,
        ConstVal::Tuple(span) => span.len.0 > 0_usize,
    };
    if truthy { Flag::Raised } else { Flag::Lowered }
}

/// Apply a Python unary operator to one evaluated [`ConstVal`].
pub(super) fn apply_unary(op: UnaryOp, mut val: ConstVal<'_>) -> Result<ConstVal<'_>, EvalFailure> {
    match op {
        UnaryOp::UAdd => match &val {
            ConstVal::Int(_) | ConstVal::Float(_) | ConstVal::Complex(_) => Ok(val),
            ConstVal::None
            | ConstVal::Ellipsis
            | ConstVal::Str(_)
            | ConstVal::Bytes(_)
            | ConstVal::Tuple(_) => Err(EvalFailure::RuntimeError),
        },
        UnaryOp::USub => match &mut val {
            ConstVal::Int(int_val) => {
                let negated = facts_bigint_ops::negate(core::mem::replace(int_val, BigInt::zero()));
                Ok(ConstVal::Int(negated))
            }
            ConstVal::Float(flt) => Ok(ConstVal::Float(FloatVal(-flt.0))),
            ConstVal::Complex(complex) => Ok(ConstVal::Complex(ComplexVal {
                re: FloatVal(-complex.re.0),
                im: FloatVal(-complex.im.0),
            })),
            ConstVal::None
            | ConstVal::Ellipsis
            | ConstVal::Str(_)
            | ConstVal::Bytes(_)
            | ConstVal::Tuple(_) => Err(EvalFailure::RuntimeError),
        },
        UnaryOp::Invert => match &val {
            ConstVal::Int(int_val) => Ok(ConstVal::Int(
                facts_bigint_ops::bitnot(int_val).map_err(map_bigint_err)?,
            )),
            ConstVal::Float(_)
            | ConstVal::Complex(_)
            | ConstVal::None
            | ConstVal::Ellipsis
            | ConstVal::Str(_)
            | ConstVal::Bytes(_)
            | ConstVal::Tuple(_) => Err(EvalFailure::RuntimeError),
        },
        UnaryOp::Not => {
            let result = Limb(u64::from(const_truthy(&val) != Flag::Raised));
            Ok(ConstVal::Int(BigInt::from_limb(result)))
        }
    }
}

/// Apply a binary operator on two `BigInt` operands under exact `CPython` rules.
fn apply_int_bin(
    op: Operator,
    lhs: &BigInt,
    rhs: &BigInt,
) -> Result<ConstVal<'static>, EvalFailure> {
    match op {
        Operator::Add => Ok(ConstVal::Int(
            facts_bigint_ops::add(lhs, rhs).map_err(map_bigint_err)?,
        )),
        Operator::Sub => Ok(ConstVal::Int(
            facts_bigint_ops::sub(lhs, rhs).map_err(map_bigint_err)?,
        )),
        Operator::Mult => Ok(ConstVal::Int(
            facts_bigint_ops::mul(lhs, rhs).map_err(map_bigint_err)?,
        )),
        Operator::Div => Ok(ConstVal::Float(
            facts_bigint_ops::true_div_f64(lhs, rhs).map_err(map_bigint_err)?,
        )),
        Operator::FloorDiv => Ok(ConstVal::Int(
            facts_bigint_ops::floor_div(lhs, rhs).map_err(map_bigint_err)?,
        )),
        Operator::Mod => Ok(ConstVal::Int(
            facts_bigint_ops::floor_mod(lhs, rhs).map_err(map_bigint_err)?,
        )),
        Operator::Pow => match facts_bigint_pow::pow(lhs, rhs).map_err(map_bigint_err)? {
            IntPowValue::Int(int_val) => Ok(ConstVal::Int(int_val)),
            IntPowValue::Float(flt) => Ok(ConstVal::Float(flt)),
        },
        Operator::LShift => Ok(ConstVal::Int(
            facts_bigint_ops::shl(lhs, rhs).map_err(map_bigint_err)?,
        )),
        Operator::RShift => Ok(ConstVal::Int(
            facts_bigint_ops::shr(lhs, rhs).map_err(map_bigint_err)?,
        )),
        Operator::BitAnd => Ok(ConstVal::Int(
            facts_bigint_ops::bitop(lhs, rhs, BitOp::And).map_err(map_bigint_err)?,
        )),
        Operator::BitOr => Ok(ConstVal::Int(
            facts_bigint_ops::bitop(lhs, rhs, BitOp::Or).map_err(map_bigint_err)?,
        )),
        Operator::BitXor => Ok(ConstVal::Int(
            facts_bigint_ops::bitop(lhs, rhs, BitOp::Xor).map_err(map_bigint_err)?,
        )),
        Operator::MatMult => Err(EvalFailure::Unsupported),
    }
}

/// Apply `CPython` float floor division (`a // b`) and modulo (`a % b`), preserving `NaN`.
fn float_divmod(lhs: FloatVal, rhs: FloatVal) -> Result<FloatDivMod, EvalFailure> {
    if rhs.0 == 0.0_f64 {
        return Err(EvalFailure::RuntimeError);
    }
    let mut rem = lhs.0 % rhs.0;
    let mut div = (lhs.0 - rem) / rhs.0;
    if rem == 0.0_f64 {
        rem = 0.0_f64.copysign(rhs.0);
    } else if (rhs.0 < 0.0_f64) != (rem < 0.0_f64) {
        rem += rhs.0;
        div -= 1.0_f64;
    } else {
        // Remainder already shares the divisor's sign or is NaN.
    }
    let floordiv = if div == 0.0_f64 {
        0.0_f64.copysign(lhs.0 * rhs.0)
    } else {
        let fl = div.floor();
        if div - fl > 0.5_f64 { fl + 1.0_f64 } else { fl }
    };
    Ok(FloatDivMod {
        floordiv: FloatVal(floordiv),
        rem: FloatVal(rem),
    })
}

/// Classify whether an IEEE-754 `f64` is a finite odd integer (`CPython` `float_pow` helper).
fn is_odd_f64_int(val: FloatVal) -> Flag {
    if !val.0.is_finite() || val.0.fract() != 0.0_f64 {
        return Flag::Lowered;
    }
    if (val.0 % 2.0_f64) == 0.0_f64 {
        Flag::Lowered
    } else {
        Flag::Raised
    }
}

/// Classification of an IEEE-754 `f64` against `CPython`'s exact small-integer complex power range (`-100..=100`).
enum SmallExactInt {
    /// Exact integer `(-1)^negative * mag` with `mag <= 100`.
    Exact {
        /// Unsigned integer magnitude in `0..=100`.
        mag: SmallExp,
        /// Raised when the integer exponent is strictly negative.
        negative: Flag,
    },
    /// Non-integer or outside `-100..=100`.
    NotSmallInt,
}

/// Extract an exact integer magnitude in `0..=100` from `val` with zero `as` casts.
fn classify_small_exact_int(val: FloatVal) -> SmallExactInt {
    if !val.0.is_finite() || val.0.fract() != 0.0_f64 {
        return SmallExactInt::NotSmallInt;
    }
    let abs_val = val.0.abs();
    if abs_val > 100.0_f64 {
        return SmallExactInt::NotSmallInt;
    }
    if abs_val == 0.0_f64 {
        return SmallExactInt::Exact {
            mag: SmallExp(0_u32),
            negative: Flag::Lowered,
        };
    }
    let bits = abs_val.to_bits();
    let Ok(exp) = u32::try_from(((bits >> 52_u32) & 0x7ff_u64).saturating_sub(1023_u64)) else {
        return SmallExactInt::NotSmallInt;
    };
    let sig = (1_u64 << 52_u32) | (bits & 0x000f_ffff_ffff_ffff_u64);
    let Ok(mag) = u32::try_from(sig >> (52_u32 - exp)) else {
        return SmallExactInt::NotSmallInt;
    };
    let negative = if val.0 < 0.0_f64 {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    SmallExactInt::Exact {
        mag: SmallExp(mag),
        negative,
    }
}

/// Raise complex `base` to a bounded integer exponent `exp <= 100` (`CPython` `c_powu`).
fn complex_powu(base: ComplexVal, exp: SmallExp) -> ComplexVal {
    let mut acc = ComplexVal {
        re: FloatVal(1.0_f64),
        im: FloatVal(0.0_f64),
    };
    let mut cur = base;
    for bit in 0_u32..7_u32 {
        let shifted = exp.0 >> bit;
        if shifted == 0_u32 {
            break;
        }
        if (shifted & 1_u32) == 1_u32 {
            acc = ComplexVal {
                re: FloatVal(acc.re.0 * cur.re.0 - acc.im.0 * cur.im.0),
                im: FloatVal(acc.re.0 * cur.im.0 + acc.im.0 * cur.re.0),
            };
        }
        if (shifted >> 1_u32) > 0_u32 {
            cur = ComplexVal {
                re: FloatVal(cur.re.0 * cur.re.0 - cur.im.0 * cur.im.0),
                im: FloatVal(cur.re.0 * cur.im.0 + cur.im.0 * cur.re.0),
            };
        }
    }
    acc
}

/// Apply `CPython` complex division using Smith's scaling formula, preserving intermediate `NaN`.
fn complex_div(lhs: ComplexVal, rhs: ComplexVal) -> Result<ComplexVal, EvalFailure> {
    let a_re = lhs.re.0;
    let a_im = lhs.im.0;
    let b_re = rhs.re.0;
    let b_im = rhs.im.0;
    if b_re == 0.0_f64 && b_im == 0.0_f64 {
        return Err(EvalFailure::RuntimeError);
    }
    let (re, im) = if b_re.abs() >= b_im.abs() {
        let ratio = b_im / b_re;
        let denom = b_re + b_im * ratio;
        ((a_re + a_im * ratio) / denom, (a_im - a_re * ratio) / denom)
    } else {
        let ratio = b_re / b_im;
        let denom = b_re * ratio + b_im;
        ((a_re * ratio + a_im) / denom, (a_im * ratio - a_re) / denom)
    };
    Ok(ComplexVal {
        re: FloatVal(re),
        im: FloatVal(im),
    })
}

/// Apply `CPython` 3.13 complex exponentiation (`Objects/complexobject.c:_Py_c_pow`),
/// matching exact operation ordering (`len *= (-at * b_im).exp()`) and preserving intermediate `NaN`.
fn complex_pow(lhs: ComplexVal, rhs: ComplexVal) -> Result<ComplexVal, EvalFailure> {
    let a_re = lhs.re.0;
    let a_im = lhs.im.0;
    let b_re = rhs.re.0;
    let b_im = rhs.im.0;
    if b_re == 0.0_f64 && b_im == 0.0_f64 {
        return Ok(ComplexVal {
            re: FloatVal(1.0_f64),
            im: FloatVal(0.0_f64),
        });
    }
    if a_re == 0.0_f64 && a_im == 0.0_f64 {
        if b_im != 0.0_f64 || b_re < 0.0_f64 {
            return Err(EvalFailure::RuntimeError);
        }
        return Ok(ComplexVal {
            re: FloatVal(0.0_f64),
            im: FloatVal(0.0_f64),
        });
    }
    let finite_inputs =
        a_re.is_finite() && a_im.is_finite() && b_re.is_finite() && b_im.is_finite();
    let res = if b_im == 0.0_f64
        && let SmallExactInt::Exact { mag, negative } = classify_small_exact_int(rhs.re)
    {
        let pow_pos = complex_powu(lhs, mag);
        if negative == Flag::Raised {
            complex_div(
                ComplexVal {
                    re: FloatVal(1.0_f64),
                    im: FloatVal(0.0_f64),
                },
                pow_pos,
            )?
        } else {
            pow_pos
        }
    } else {
        let vabs = a_re.hypot(a_im);
        let mut len = vabs.powf(b_re);
        let at = a_im.atan2(a_re);
        let mut phase = at * b_re;
        if b_im != 0.0_f64 {
            len *= (-at * b_im).exp();
            phase += b_im * vabs.ln();
        }
        ComplexVal {
            re: FloatVal(len * phase.cos()),
            im: FloatVal(len * phase.sin()),
        }
    };
    if (res.re.0.is_infinite() || res.im.0.is_infinite()) && finite_inputs {
        return Err(EvalFailure::RuntimeError);
    }
    Ok(res)
}

/// Apply `CPython` IEEE-754 float exponentiation (`Objects/floatobject.c:float_pow`),
/// preserving intermediate `NaN` (`NaN**0 == 1.0`, `1.0**NaN == 1.0`) and promoting
/// finite negative bases with non-integer finite exponents to `ConstVal::Complex`.
fn float_pow(lhs: FloatVal, rhs: FloatVal) -> Result<ConstVal<'static>, EvalFailure> {
    if rhs.0 == 0.0_f64 {
        return Ok(ConstVal::Float(FloatVal(1.0_f64)));
    }
    if lhs.0.to_bits() == 1.0_f64.to_bits() {
        return Ok(ConstVal::Float(FloatVal(1.0_f64)));
    }
    if lhs.0.is_nan() || rhs.0.is_nan() {
        return Ok(ConstVal::Float(FloatVal(f64::NAN)));
    }
    if rhs.0.is_infinite() {
        let abs_lhs = lhs.0.abs();
        if abs_lhs.to_bits() == 1.0_f64.to_bits() {
            return Ok(ConstVal::Float(FloatVal(1.0_f64)));
        }
        let val = if (abs_lhs > 1.0_f64) == (rhs.0 > 0.0_f64) {
            f64::INFINITY
        } else {
            0.0_f64
        };
        return Ok(ConstVal::Float(FloatVal(val)));
    }
    if lhs.0.is_infinite() {
        let odd_int = is_odd_f64_int(rhs);
        let val = if lhs.0 > 0.0_f64 {
            if rhs.0 > 0.0_f64 {
                f64::INFINITY
            } else {
                0.0_f64
            }
        } else if rhs.0 > 0.0_f64 {
            if odd_int == Flag::Raised {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            }
        } else if odd_int == Flag::Raised {
            -0.0_f64
        } else {
            0.0_f64
        };
        return Ok(ConstVal::Float(FloatVal(val)));
    }
    if lhs.0 == 0.0_f64 {
        if rhs.0 < 0.0_f64 {
            return Err(EvalFailure::RuntimeError);
        }
        let val = if lhs.0.is_sign_negative() && is_odd_f64_int(rhs) == Flag::Raised {
            -0.0_f64
        } else {
            0.0_f64
        };
        return Ok(ConstVal::Float(FloatVal(val)));
    }
    if lhs.0 < 0.0_f64 && rhs.0.fract() != 0.0_f64 {
        let vabs = lhs.0.hypot(0.0_f64);
        let len = vabs.powf(rhs.0);
        let phase = 0.0_f64.atan2(lhs.0) * rhs.0;
        let re = len * phase.cos();
        let im = len * phase.sin();
        if re.is_infinite() || im.is_infinite() {
            return Err(EvalFailure::RuntimeError);
        }
        return Ok(ConstVal::Complex(ComplexVal {
            re: FloatVal(re),
            im: FloatVal(im),
        }));
    }
    let res = lhs.0.powf(rhs.0);
    if res.is_infinite() {
        return Err(EvalFailure::RuntimeError);
    }
    Ok(ConstVal::Float(FloatVal(res)))
}

/// Apply a non-`Pow` binary operator on two IEEE-754 `f64` operands, preserving intermediate `NaN`.
fn apply_float_non_pow(
    op: Operator,
    lhs: FloatVal,
    rhs: FloatVal,
) -> Result<ConstVal<'static>, EvalFailure> {
    let val = match op {
        Operator::Add => FloatVal(lhs.0 + rhs.0),
        Operator::Sub => FloatVal(lhs.0 - rhs.0),
        Operator::Mult => FloatVal(lhs.0 * rhs.0),
        Operator::Div => {
            if rhs.0 == 0.0_f64 {
                return Err(EvalFailure::RuntimeError);
            }
            FloatVal(lhs.0 / rhs.0)
        }
        Operator::FloorDiv => float_divmod(lhs, rhs)?.floordiv,
        Operator::Mod => float_divmod(lhs, rhs)?.rem,
        Operator::MatMult => return Err(EvalFailure::Unsupported),
        Operator::Pow
        | Operator::LShift
        | Operator::RShift
        | Operator::BitOr
        | Operator::BitXor
        | Operator::BitAnd => return Err(EvalFailure::RuntimeError),
    };
    Ok(ConstVal::Float(val))
}

/// Convert a numeric [`ConstVal`] (`Int`, `Float`, or `Complex`) into [`ComplexVal`] for complex arithmetic.
fn to_complex_val(val: &ConstVal<'_>) -> Result<ComplexVal, EvalFailure> {
    match val {
        ConstVal::Int(int_val) => Ok(ComplexVal {
            re: int_val.to_f64().map_err(map_bigint_err)?,
            im: FloatVal(0.0_f64),
        }),
        ConstVal::Float(flt) => Ok(ComplexVal {
            re: *flt,
            im: FloatVal(0.0_f64),
        }),
        ConstVal::Complex(complex) => Ok(*complex),
        ConstVal::None
        | ConstVal::Ellipsis
        | ConstVal::Str(_)
        | ConstVal::Bytes(_)
        | ConstVal::Tuple(_) => Err(EvalFailure::RuntimeError),
    }
}

/// Apply a Python binary operator to `(lhs, rhs)` under exact `CPython` promotion rules.
pub(super) fn apply_bin<'a>(
    op: Operator,
    mut lhs: ConstVal<'a>,
    rhs: &ConstVal<'a>,
) -> Result<ConstVal<'a>, EvalFailure> {
    match (&mut lhs, rhs) {
        (ConstVal::Int(lv), ConstVal::Int(rv)) => apply_int_bin(op, lv, rv),
        (ConstVal::Float(lv), ConstVal::Float(rv)) => {
            if op == Operator::Pow {
                float_pow(*lv, *rv)
            } else {
                apply_float_non_pow(op, *lv, *rv)
            }
        }
        (ConstVal::Int(lv), ConstVal::Float(rv)) => {
            let lv_f = lv.to_f64().map_err(map_bigint_err)?;
            if op == Operator::Pow {
                float_pow(lv_f, *rv)
            } else {
                apply_float_non_pow(op, lv_f, *rv)
            }
        }
        (ConstVal::Float(lv), ConstVal::Int(rv)) => {
            let rv_f = rv.to_f64().map_err(map_bigint_err)?;
            if op == Operator::Pow {
                float_pow(*lv, rv_f)
            } else {
                apply_float_non_pow(op, *lv, rv_f)
            }
        }
        (lhs_ref @ ConstVal::Complex(_), rhs_ref) | (lhs_ref, rhs_ref @ ConstVal::Complex(_)) => {
            let lhs_c = to_complex_val(lhs_ref)?;
            let rhs_c = to_complex_val(rhs_ref)?;
            let res = match op {
                Operator::Add => ComplexVal {
                    re: FloatVal(lhs_c.re.0 + rhs_c.re.0),
                    im: FloatVal(lhs_c.im.0 + rhs_c.im.0),
                },
                Operator::Sub => ComplexVal {
                    re: FloatVal(lhs_c.re.0 - rhs_c.re.0),
                    im: FloatVal(lhs_c.im.0 - rhs_c.im.0),
                },
                Operator::Mult => ComplexVal {
                    re: FloatVal(lhs_c.re.0 * rhs_c.re.0 - lhs_c.im.0 * rhs_c.im.0),
                    im: FloatVal(lhs_c.re.0 * rhs_c.im.0 + lhs_c.im.0 * rhs_c.re.0),
                },
                Operator::Div => complex_div(lhs_c, rhs_c)?,
                Operator::Pow => complex_pow(lhs_c, rhs_c)?,
                Operator::MatMult => return Err(EvalFailure::Unsupported),
                Operator::Mod
                | Operator::LShift
                | Operator::RShift
                | Operator::BitOr
                | Operator::BitXor
                | Operator::BitAnd
                | Operator::FloorDiv => return Err(EvalFailure::RuntimeError),
            };
            Ok(ConstVal::Complex(res))
        }
        (ConstVal::Str(lv), ConstVal::Str(rv)) if op == Operator::Add => {
            let total = lv.0.len().saturating_add(rv.0.len());
            if total > MAX_CONCAT_BYTES {
                return Err(EvalFailure::LimitExceeded);
            }
            let mut combined = core::mem::replace(&mut lv.0, Cow::Borrowed(EMPTY_STR)).into_owned();
            combined.reserve(rv.0.len());
            combined.push_str(rv.0.as_ref());
            Ok(ConstVal::Str(ConstText(Cow::Owned(combined))))
        }
        (ConstVal::Bytes(lv), ConstVal::Bytes(rv)) if op == Operator::Add => {
            let total = lv.0.len().saturating_add(rv.0.len());
            if total > MAX_CONCAT_BYTES {
                return Err(EvalFailure::LimitExceeded);
            }
            let mut combined = core::mem::replace(&mut lv.0, Cow::Borrowed(&[])).into_owned();
            combined.reserve(rv.0.len());
            combined.extend_from_slice(rv.0.as_ref());
            Ok(ConstVal::Bytes(ConstBytes(Cow::Owned(combined))))
        }
        _ => Err(if op == Operator::MatMult {
            EvalFailure::Unsupported
        } else {
            EvalFailure::RuntimeError
        }),
    }
}

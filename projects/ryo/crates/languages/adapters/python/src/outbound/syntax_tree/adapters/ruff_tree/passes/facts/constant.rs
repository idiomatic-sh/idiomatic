//! Iterative compile-time Python constant expression evaluator for `SyntaxProperty::ConstantKey`.
//!
//! Produces a canonical runtime-value equality key matching `CPython` `hash`/`==` semantics across
//! `None`, `Ellipsis`, `str`, `bytes`, `bool`/`int`/`float`/`complex`, pure numeric unary/binary
//! arithmetic, and arbitrarily nested pure constant tuples. Returns `Err(FactMiss::Inapplicable)`
//! (`SyntaxValue::Absent`) for any non-constant expression, `NaN`, runtime error (`ZeroDivisionError`,
//! `OverflowError`, `TypeError`), or expression exceeding bounded arithmetic limits.

use super::super::super::types::FactMiss;
use super::bigint::{BigInt, BitOp, ExactFloatInt, IntPowValue};
use core::fmt::Write as _;
use ruff_python_ast::{
    AnyNodeRef, ExprFString, ExprRef, FStringPartRef, InterpolatedStringElement, Number, Operator,
    UnaryOp,
};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;

/// Maximum byte length allowed for compile-time string/bytes `+` concatenation results.
const MAX_CONCAT_BYTES: usize = 4_096_usize;

/// Evaluated pure compile-time Python constant value.
enum ConstVal {
    /// Python `None`.
    None,
    /// Python `...` (`Ellipsis`).
    Ellipsis,
    /// Python `str` value.
    Str(String),
    /// Python `bytes` value.
    Bytes(Vec<u8>),
    /// Python `int` (and `bool`, since `True == 1` and `False == 0` in Python).
    Int(BigInt),
    /// Non-NaN IEEE-754 `float` (including `+/-inf`; exact integers collapse on key emission).
    Float(f64),
    /// Non-NaN IEEE-754 `complex` (`(real, imag)`).
    Complex(f64, f64),
    /// Pure constant Python `tuple`.
    Tuple(Vec<ConstVal>),
}

impl Drop for ConstVal {
    fn drop(&mut self) {
        if let Self::Tuple(elts) = self
            && !elts.is_empty()
        {
            let mut stack = core::mem::take(elts);
            while let Some(mut item) = stack.pop() {
                if let Self::Tuple(children) = &mut item {
                    stack.append(children);
                }
            }
        }
    }
}

/// Iterative evaluation worklist item for [`eval_expr`].
enum EvalWork<'a> {
    /// Evaluate `expr` and push one [`ConstVal`] onto the value stack.
    Expr(ExprRef<'a>),
    /// Pop one [`ConstVal`], apply `op`, and push the result.
    ApplyUnary(UnaryOp),
    /// Pop `(rhs, lhs)` (in stack order), apply `op`, and push the result.
    ApplyBin(Operator),
    /// Pop `count` elements from the value stack and assemble a [`ConstVal::Tuple`].
    BuildTuple(usize),
}

/// Append literal elements of one f-string part into `out`, rejecting any interpolation.
fn append_fstring_literals(
    elements: &[InterpolatedStringElement],
    out: &mut String,
) -> Result<(), FactMiss> {
    for elt in elements {
        match elt {
            InterpolatedStringElement::Literal(lit) => out.push_str(lit.value.as_ref()),
            InterpolatedStringElement::Interpolation(_) => {
                return Err(FactMiss::Inapplicable);
            }
        }
    }
    Ok(())
}

/// Evaluate a pure `ExprFString` if and only if it contains zero interpolations.
fn eval_const_fstring(expr: &ExprFString) -> Result<ConstVal, FactMiss> {
    let mut out = String::new();
    for part in &expr.value {
        match part {
            FStringPartRef::Literal(lit) => out.push_str(lit.value.as_ref()),
            FStringPartRef::FString(fstr) => append_fstring_literals(&fstr.elements, &mut out)?,
        }
    }
    Ok(ConstVal::Str(out))
}

/// Evaluate a single leaf literal expression into a [`ConstVal`].
fn eval_leaf_expr(expr: ExprRef<'_>) -> Result<ConstVal, FactMiss> {
    match expr {
        ExprRef::NoneLiteral(_) => Ok(ConstVal::None),
        ExprRef::EllipsisLiteral(_) => Ok(ConstVal::Ellipsis),
        ExprRef::BooleanLiteral(lit) => Ok(ConstVal::Int(BigInt::from_u64(u64::from(u8::from(
            lit.value,
        ))))),
        ExprRef::NumberLiteral(lit) => match &lit.value {
            Number::Int(val) => Ok(ConstVal::Int(BigInt::from_ruff_int(val)?)),
            Number::Float(val) => {
                if val.is_nan() {
                    return Err(FactMiss::Inapplicable);
                }
                Ok(ConstVal::Float(*val))
            }
            Number::Complex { real, imag } => {
                if real.is_nan() || imag.is_nan() {
                    return Err(FactMiss::Inapplicable);
                }
                Ok(ConstVal::Complex(*real, *imag))
            }
        },
        ExprRef::StringLiteral(lit) => Ok(ConstVal::Str(lit.value.to_str().to_owned())),
        ExprRef::BytesLiteral(lit) => Ok(ConstVal::Bytes(lit.value.bytes().collect())),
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
        | ExprRef::IpyEscapeCommand(_) => Err(FactMiss::Inapplicable),
    }
}

/// Truthiness of a pure Python constant value for unary `not`.
fn const_truthy(val: &ConstVal) -> Flag {
    let truthy = match val {
        ConstVal::None => false,
        ConstVal::Ellipsis => true,
        ConstVal::Str(text) => !text.is_empty(),
        ConstVal::Bytes(raw) => !raw.is_empty(),
        ConstVal::Int(int_val) => int_val.is_zero() == Flag::Lowered,
        ConstVal::Float(flt) => *flt != 0.0_f64,
        ConstVal::Complex(re, im) => *re != 0.0_f64 || *im != 0.0_f64,
        ConstVal::Tuple(elts) => !elts.is_empty(),
    };
    if truthy { Flag::Raised } else { Flag::Lowered }
}

/// Apply a Python unary operator to one evaluated [`ConstVal`].
fn apply_unary(op: UnaryOp, val: ConstVal) -> Result<ConstVal, FactMiss> {
    match op {
        UnaryOp::UAdd => match &val {
            ConstVal::Int(_) | ConstVal::Float(_) | ConstVal::Complex(_, _) => Ok(val),
            ConstVal::None
            | ConstVal::Ellipsis
            | ConstVal::Str(_)
            | ConstVal::Bytes(_)
            | ConstVal::Tuple(_) => Err(FactMiss::Inapplicable),
        },
        UnaryOp::USub => match &val {
            ConstVal::Int(int_val) => Ok(ConstVal::Int(int_val.clone().negate())),
            ConstVal::Float(flt) => Ok(ConstVal::Float(-*flt)),
            ConstVal::Complex(re, im) => Ok(ConstVal::Complex(-*re, -*im)),
            ConstVal::None
            | ConstVal::Ellipsis
            | ConstVal::Str(_)
            | ConstVal::Bytes(_)
            | ConstVal::Tuple(_) => Err(FactMiss::Inapplicable),
        },
        UnaryOp::Invert => match &val {
            ConstVal::Int(int_val) => Ok(ConstVal::Int(int_val.bitnot()?)),
            ConstVal::Float(_)
            | ConstVal::Complex(_, _)
            | ConstVal::None
            | ConstVal::Ellipsis
            | ConstVal::Str(_)
            | ConstVal::Bytes(_)
            | ConstVal::Tuple(_) => Err(FactMiss::Inapplicable),
        },
        UnaryOp::Not => {
            let result = u64::from(const_truthy(&val) != Flag::Raised);
            Ok(ConstVal::Int(BigInt::from_u64(result)))
        }
    }
}

/// Apply a binary operator on two `BigInt` operands under exact `CPython` rules.
fn apply_int_bin(op: Operator, lhs: &BigInt, rhs: &BigInt) -> Result<ConstVal, FactMiss> {
    match op {
        Operator::Add => Ok(ConstVal::Int(lhs.add(rhs)?)),
        Operator::Sub => Ok(ConstVal::Int(lhs.sub(rhs)?)),
        Operator::Mult => Ok(ConstVal::Int(lhs.mul(rhs)?)),
        Operator::Div => {
            let res = lhs.true_div_f64(rhs)?;
            if res.is_nan() {
                return Err(FactMiss::Inapplicable);
            }
            Ok(ConstVal::Float(res))
        }
        Operator::FloorDiv => Ok(ConstVal::Int(lhs.floor_div(rhs)?)),
        Operator::Mod => Ok(ConstVal::Int(lhs.floor_mod(rhs)?)),
        Operator::Pow => match lhs.pow(rhs)? {
            IntPowValue::Int(int_val) => Ok(ConstVal::Int(int_val)),
            IntPowValue::Float(flt) => Ok(ConstVal::Float(flt)),
        },
        Operator::LShift => Ok(ConstVal::Int(lhs.shl(rhs)?)),
        Operator::RShift => Ok(ConstVal::Int(lhs.shr(rhs)?)),
        Operator::BitAnd => Ok(ConstVal::Int(lhs.bitop(rhs, BitOp::And)?)),
        Operator::BitOr => Ok(ConstVal::Int(lhs.bitop(rhs, BitOp::Or)?)),
        Operator::BitXor => Ok(ConstVal::Int(lhs.bitop(rhs, BitOp::Xor)?)),
        Operator::MatMult => Err(FactMiss::Inapplicable),
    }
}

/// Apply `CPython` float floor division (`a // b`) and modulo (`a % b`).
fn float_divmod(lhs: f64, rhs: f64) -> Result<(f64, f64), FactMiss> {
    if rhs == 0.0_f64 {
        return Err(FactMiss::Inapplicable);
    }
    let mut rem = lhs % rhs;
    let mut div = (lhs - rem) / rhs;
    if rem == 0.0_f64 {
        rem = 0.0_f64.copysign(rhs);
    } else if (rhs < 0.0_f64) != (rem < 0.0_f64) {
        rem += rhs;
        div -= 1.0_f64;
    } else {
        // Remainder already shares the divisor's sign.
    }
    let floordiv = if div == 0.0_f64 {
        0.0_f64.copysign(lhs * rhs)
    } else {
        let fl = div.floor();
        if div - fl > 0.5_f64 { fl + 1.0_f64 } else { fl }
    };
    Ok((floordiv, rem))
}

/// Apply a binary operator on two IEEE-754 `f64` operands under `CPython` rules.
fn apply_float_bin(op: Operator, lhs: f64, rhs: f64) -> Result<ConstVal, FactMiss> {
    let val = match op {
        Operator::Add => lhs + rhs,
        Operator::Sub => lhs - rhs,
        Operator::Mult => lhs * rhs,
        Operator::Div => {
            if rhs == 0.0_f64 {
                return Err(FactMiss::Inapplicable);
            }
            lhs / rhs
        }
        Operator::FloorDiv => float_divmod(lhs, rhs)?.0,
        Operator::Mod => float_divmod(lhs, rhs)?.1,
        Operator::Pow => {
            if lhs == 0.0_f64 && rhs < 0.0_f64 {
                return Err(FactMiss::Inapplicable);
            }
            if lhs < 0.0_f64 && rhs.fract() != 0.0_f64 {
                // Negative float to fractional power produces a complex number in Python 3.
                return Err(FactMiss::Inapplicable);
            }
            let res = lhs.powf(rhs);
            if res.is_infinite() && lhs.is_finite() && rhs.is_finite() {
                return Err(FactMiss::Overflow);
            }
            res
        }
        Operator::MatMult
        | Operator::LShift
        | Operator::RShift
        | Operator::BitOr
        | Operator::BitXor
        | Operator::BitAnd => return Err(FactMiss::Inapplicable),
    };
    if val.is_nan() {
        return Err(FactMiss::Inapplicable);
    }
    Ok(ConstVal::Float(val))
}

/// Apply `CPython` complex division using Smith's scaling formula to prevent spurious overflow.
fn complex_div(a_re: f64, a_im: f64, b_re: f64, b_im: f64) -> Result<(f64, f64), FactMiss> {
    if b_re == 0.0_f64 && b_im == 0.0_f64 {
        return Err(FactMiss::Inapplicable);
    }
    let (re, im) = if b_re.abs() >= b_im.abs() {
        let ratio = b_im / b_re;
        let denom = b_re + b_im * ratio;
        ((a_re + a_im * ratio) / denom, (a_im - a_re * ratio) / denom)
    } else {
        let ratio = b_re / b_im;
        let denom = b_im + b_re * ratio;
        ((a_re * ratio + a_im) / denom, (a_im * ratio - a_re) / denom)
    };
    if re.is_nan() || im.is_nan() {
        return Err(FactMiss::Inapplicable);
    }
    Ok((re, im))
}

/// Apply a binary operator on two complex operands `(a_re, a_im)` and `(b_re, b_im)`.
fn apply_complex_bin(op: Operator, lhs: (f64, f64), rhs: (f64, f64)) -> Result<ConstVal, FactMiss> {
    let (a_re, a_im) = lhs;
    let (b_re, b_im) = rhs;
    let (re, im) = match op {
        Operator::Add => (a_re + b_re, a_im + b_im),
        Operator::Sub => (a_re - b_re, a_im - b_im),
        Operator::Mult => (a_re * b_re - a_im * b_im, a_re * b_im + a_im * b_re),
        Operator::Div => complex_div(a_re, a_im, b_re, b_im)?,
        Operator::Mod
        | Operator::Pow
        | Operator::LShift
        | Operator::RShift
        | Operator::BitOr
        | Operator::BitXor
        | Operator::BitAnd
        | Operator::FloorDiv
        | Operator::MatMult => return Err(FactMiss::Inapplicable),
    };
    if re.is_nan() || im.is_nan() {
        return Err(FactMiss::Inapplicable);
    }
    Ok(ConstVal::Complex(re, im))
}

/// Convert a real [`ConstVal`] (`Int` or `Float`) into `(re, 0.0)` for complex promotion.
fn to_complex_pair(val: &ConstVal) -> Result<(f64, f64), FactMiss> {
    match val {
        ConstVal::Int(int_val) => Ok((int_val.to_f64()?, 0.0_f64)),
        ConstVal::Float(flt) => Ok((*flt, 0.0_f64)),
        ConstVal::Complex(re, im) => Ok((*re, *im)),
        ConstVal::None
        | ConstVal::Ellipsis
        | ConstVal::Str(_)
        | ConstVal::Bytes(_)
        | ConstVal::Tuple(_) => Err(FactMiss::Inapplicable),
    }
}

/// Apply a Python binary operator to `(lhs, rhs)` under exact `CPython` promotion rules.
fn apply_bin(op: Operator, mut lhs: ConstVal, rhs: &ConstVal) -> Result<ConstVal, FactMiss> {
    match (&mut lhs, rhs) {
        (ConstVal::Int(lv), ConstVal::Int(rv)) => apply_int_bin(op, lv, rv),
        (ConstVal::Float(lv), ConstVal::Float(rv)) => apply_float_bin(op, *lv, *rv),
        (ConstVal::Int(lv), ConstVal::Float(rv)) => apply_float_bin(op, lv.to_f64()?, *rv),
        (ConstVal::Float(lv), ConstVal::Int(rv)) => apply_float_bin(op, *lv, rv.to_f64()?),
        (lhs_ref @ ConstVal::Complex(_, _), rhs_ref)
        | (lhs_ref, rhs_ref @ ConstVal::Complex(_, _)) => {
            apply_complex_bin(op, to_complex_pair(lhs_ref)?, to_complex_pair(rhs_ref)?)
        }
        (ConstVal::Str(lv), ConstVal::Str(rv)) if op == Operator::Add => {
            if lv.len().saturating_add(rv.len()) > MAX_CONCAT_BYTES {
                return Err(FactMiss::Overflow);
            }
            let mut combined = core::mem::take(lv);
            combined.push_str(rv);
            Ok(ConstVal::Str(combined))
        }
        (ConstVal::Bytes(lv), ConstVal::Bytes(rv)) if op == Operator::Add => {
            if lv.len().saturating_add(rv.len()) > MAX_CONCAT_BYTES {
                return Err(FactMiss::Overflow);
            }
            let mut combined = core::mem::take(lv);
            combined.extend_from_slice(rv);
            Ok(ConstVal::Bytes(combined))
        }
        _ => Err(FactMiss::Inapplicable),
    }
}

/// Iteratively evaluate `root` into a pure compile-time [`ConstVal`] with O(1) native stack.
fn eval_expr(root: ExprRef<'_>) -> Result<ConstVal, FactMiss> {
    let mut work = vec![EvalWork::Expr(root)];
    let mut values: Vec<ConstVal> = Vec::new();
    while let Some(step) = work.pop() {
        match step {
            EvalWork::Expr(ExprRef::UnaryOp(unary)) => {
                work.push(EvalWork::ApplyUnary(unary.op));
                work.push(EvalWork::Expr(ExprRef::from(unary.operand.as_ref())));
            }
            EvalWork::Expr(ExprRef::BinOp(bin)) => {
                work.push(EvalWork::ApplyBin(bin.op));
                work.push(EvalWork::Expr(ExprRef::from(bin.right.as_ref())));
                work.push(EvalWork::Expr(ExprRef::from(bin.left.as_ref())));
            }
            EvalWork::Expr(ExprRef::Tuple(tup)) => {
                work.push(EvalWork::BuildTuple(tup.elts.len()));
                work.extend(
                    tup.elts
                        .iter()
                        .rev()
                        .map(|elt| EvalWork::Expr(ExprRef::from(elt))),
                );
            }
            EvalWork::Expr(other) => {
                values.push(eval_leaf_expr(other)?);
            }
            EvalWork::ApplyUnary(op) => {
                let operand = values.pop().ok_or(FactMiss::Inapplicable)?;
                values.push(apply_unary(op, operand)?);
            }
            EvalWork::ApplyBin(op) => {
                let rhs = values.pop().ok_or(FactMiss::Inapplicable)?;
                let lhs = values.pop().ok_or(FactMiss::Inapplicable)?;
                values.push(apply_bin(op, lhs, &rhs)?);
            }
            EvalWork::BuildTuple(count) => {
                let split = values
                    .len()
                    .checked_sub(count)
                    .ok_or(FactMiss::Inapplicable)?;
                let elts: Vec<ConstVal> = values.drain(split..).collect();
                values.push(ConstVal::Tuple(elts));
            }
        }
    }
    let result = values.pop().ok_or(FactMiss::Inapplicable)?;
    if !values.is_empty() {
        return Err(FactMiss::Inapplicable);
    }
    Ok(result)
}

/// Append the canonical key for a non-NaN real `f64` into `out`, unifying exact integers with `Int`.
fn write_canonical_float(val: f64, out: &mut String) -> Result<(), FactMiss> {
    match BigInt::from_exact_f64(val) {
        ExactFloatInt::Nan => Err(FactMiss::Inapplicable),
        ExactFloatInt::Int(int_val) => {
            int_val.write_constant_key(out);
            Ok(())
        }
        ExactFloatInt::NonInt(non_int) => {
            if let Err(err) = write!(out, "F:{:016x}", non_int.to_bits()) {
                debug_assert!(!err.to_string().is_empty(), "String write never fails");
            }
            Ok(())
        }
    }
}

/// Append the canonical key for a scalar [`ConstVal`] into `out`.
fn write_scalar_key(val: &ConstVal, out: &mut String) -> Result<(), FactMiss> {
    match val {
        ConstVal::None => out.push('N'),
        ConstVal::Ellipsis => out.push('E'),
        ConstVal::Str(text) => {
            out.push_str("S:");
            out.push_str(text);
        }
        ConstVal::Bytes(bytes) => {
            out.push_str("B:");
            for byte in bytes {
                if let Err(err) = write!(out, "{byte:02x}") {
                    debug_assert!(!err.to_string().is_empty(), "String write never fails");
                }
            }
        }
        ConstVal::Int(int_val) => int_val.write_constant_key(out),
        ConstVal::Float(flt) => write_canonical_float(*flt, out)?,
        ConstVal::Complex(re, im) => {
            if re.is_nan() || im.is_nan() {
                return Err(FactMiss::Inapplicable);
            }
            if *im == 0.0_f64 {
                write_canonical_float(*re, out)?;
            } else {
                let re_norm = if *re == 0.0_f64 { 0.0_f64 } else { *re };
                if let Err(err) = write!(out, "C:{:016x}:{:016x}", re_norm.to_bits(), im.to_bits())
                {
                    debug_assert!(!err.to_string().is_empty(), "String write never fails");
                }
            }
        }
        ConstVal::Tuple(_) => return Err(FactMiss::Inapplicable),
    }
    Ok(())
}

/// Iterative post-order encoding worklist item for [`encode_constant_key`].
enum EncodeWork<'a> {
    /// Encode one [`ConstVal`] and push its canonical string onto the encoded stack.
    Val(&'a ConstVal),
    /// Pop `count` encoded strings and wrap them in `T(<count>:<len>:<elem>;...)`.
    FinishTuple(usize),
}

/// Fold the top `count` encoded slices in `buf` into a length-prefixed `T(...)` slice using `tmp`.
fn finish_tuple_encoding(
    buf: &mut String,
    tmp: &mut String,
    spans: &mut Vec<(usize, usize)>,
    count: usize,
) -> Result<(), FactMiss> {
    let split = spans
        .len()
        .checked_sub(count)
        .ok_or(FactMiss::Inapplicable)?;
    let base_start = spans.get(split).map_or(buf.len(), |&(start, _)| start);
    tmp.clear();
    if let Err(err) = write!(tmp, "T({count}:") {
        debug_assert!(!err.to_string().is_empty(), "String write never fails");
    }
    if let Some(tail) = spans.get(split..) {
        for &(start, end) in tail {
            if let Some(slice) = buf.get(start..end)
                && let Err(err) = write!(tmp, "{}:{slice};", slice.len())
            {
                debug_assert!(!err.to_string().is_empty(), "String write never fails");
            }
        }
    }
    tmp.push(')');
    spans.truncate(split);
    buf.truncate(base_start);
    let new_start = buf.len();
    buf.push_str(tmp);
    spans.push((new_start, buf.len()));
    Ok(())
}

/// Iteratively encode a [`ConstVal`] into an injective, collision-free canonical key string.
fn encode_constant_key(root: &ConstVal) -> Result<String, FactMiss> {
    let mut work = vec![EncodeWork::Val(root)];
    let mut buf = String::new();
    let mut tmp = String::new();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    while let Some(step) = work.pop() {
        match step {
            EncodeWork::Val(ConstVal::Tuple(elts)) => {
                work.push(EncodeWork::FinishTuple(elts.len()));
                work.extend(elts.iter().rev().map(EncodeWork::Val));
            }
            EncodeWork::Val(scalar) => {
                let start = buf.len();
                write_scalar_key(scalar, &mut buf)?;
                spans.push((start, buf.len()));
            }
            EncodeWork::FinishTuple(count) => {
                finish_tuple_encoding(&mut buf, &mut tmp, &mut spans, count)?;
            }
        }
    }
    if spans.len() != 1_usize {
        return Err(FactMiss::Inapplicable);
    }
    Ok(buf)
}

/// Compute `SyntaxProperty::ConstantKey` for a pure compile-time Python constant expression.
pub(super) fn constant_key(node: AnyNodeRef<'_>) -> Result<SyntaxValue, FactMiss> {
    let expr = node.as_expr_ref().ok_or(FactMiss::Inapplicable)?;
    let val = eval_expr(expr)?;
    let key = encode_constant_key(&val)?;
    Ok(SyntaxValue::Text(key.into()))
}

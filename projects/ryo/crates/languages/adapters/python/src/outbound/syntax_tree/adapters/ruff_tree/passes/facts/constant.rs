//! Iterative compile-time Python constant expression evaluator for `SyntaxProperty::ConstantKey`.
//!
//! Produces a canonical runtime-value equality key matching `CPython` `hash`/`==` semantics across
//! `None`, `Ellipsis`, `str`, `bytes`, `bool`/`int`/`float`/`complex`, pure numeric unary/binary
//! arithmetic, and arbitrarily nested pure constant tuples. Returns `Err(FactMiss::Inapplicable)`
//! (`SyntaxValue::Absent`) for any non-constant expression, `NaN`, runtime error (`ZeroDivisionError`,
//! `OverflowError`, `TypeError`), or expression exceeding bounded arithmetic limits.

mod arith;
mod encode;

use super::super::super::types::FactMiss;
use super::bigint::BigInt;
use ruff_python_ast::{AnyNodeRef, ExprRef, Operator, UnaryOp};
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use std::borrow::Cow;

/// Evaluated pure compile-time Python constant value.
enum ConstVal<'a> {
    /// Python `None`.
    None,
    /// Python `...` (`Ellipsis`).
    Ellipsis,
    /// Python `str` value (borrowed directly when single-part).
    Str(Cow<'a, str>),
    /// Python `bytes` value (borrowed directly when single-part).
    Bytes(Cow<'a, [u8]>),
    /// Python `int` (and `bool`, since `True == 1` and `False == 0` in Python).
    Int(BigInt),
    /// Non-NaN IEEE-754 `float` (including `+/-inf`; exact integers collapse on key emission).
    Float(f64),
    /// Non-NaN IEEE-754 `complex` (`(real, imag)`).
    Complex(f64, f64),
    /// Pure constant Python `tuple`.
    Tuple(Vec<ConstVal<'a>>),
}

impl Drop for ConstVal<'_> {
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

/// Iteratively evaluate `root` into a pure compile-time [`ConstVal`] with O(1) native stack.
fn eval_expr(root: ExprRef<'_>) -> Result<ConstVal<'_>, FactMiss> {
    let mut work = Vec::with_capacity(8_usize);
    work.push(EvalWork::Expr(root));
    let mut values = Vec::with_capacity(8_usize);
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
                values.push(arith::eval_leaf_expr(other)?);
            }
            EvalWork::ApplyUnary(op) => {
                let operand = values.pop().ok_or(FactMiss::Inapplicable)?;
                values.push(arith::apply_unary(op, operand)?);
            }
            EvalWork::ApplyBin(op) => {
                let rhs = values.pop().ok_or(FactMiss::Inapplicable)?;
                let lhs = values.pop().ok_or(FactMiss::Inapplicable)?;
                values.push(arith::apply_bin(op, lhs, &rhs)?);
            }
            EvalWork::BuildTuple(count) => {
                let split = values
                    .len()
                    .checked_sub(count)
                    .ok_or(FactMiss::Inapplicable)?;
                let elts: Vec<ConstVal<'_>> = values.drain(split..).collect();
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

/// Compute `SyntaxProperty::ConstantKey` for a pure compile-time Python constant expression.
pub(super) fn constant_key(node: AnyNodeRef<'_>) -> Result<SyntaxValue, FactMiss> {
    let expr = node.as_expr_ref().ok_or(FactMiss::Inapplicable)?;
    let val = eval_expr(expr)?;
    let key = encode::encode_constant_key(&val)?;
    Ok(SyntaxValue::Text(key.into()))
}

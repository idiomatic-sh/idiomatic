//! Iterative compile-time Python constant expression evaluator for `SyntaxProperty::ConstantKey`.
//!
//! Produces a canonical runtime-value equality key matching `CPython` `hash`/`==` semantics across
//! `None`, `Ellipsis`, `str`, `bytes`, `bool`/`int`/`float`/`complex`, pure numeric unary/binary
//! arithmetic, and arbitrarily nested pure constant tuples. Preserves intermediate `NaN` values
//! through enclosing operations (`(1e999-1e999)**0 == 1.0`, `1**(1e999-1e999) == 1.0`,
//! `not (1e999-1e999) == False`) and suppresses key emission only at the outermost boundary when
//! the final value is `NaN` or contains a `NaN` tuple element. Explicitly distinguishes
//! [`EvalFailure::LimitExceeded`] from [`EvalFailure::NotConstant`], [`EvalFailure::NonEquatableNan`],
//! [`EvalFailure::RuntimeError`], and [`EvalFailure::Unsupported`].

use super::super::types::TextScratch;
use super::facts_constant_arith;
use super::facts_constant_encode::{self, ConstVal, EvalFailure, TupleCount};
use compact_str::CompactString;
use ruff_python_ast::{AnyNodeRef, Expr, ExprRef, Operator, UnaryOp};

/// Inline capacity for constant evaluation stacks (zero heap allocs for common expressions).
const INLINE_EVAL_CAP: usize = 16_usize;

/// Active item count inside an inline-first constant evaluation stack.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct EvalDepth(usize);

/// Structured outcome of evaluating `SyntaxProperty::ConstantKey` on a Python expression.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ConstantEvalOutcome {
    /// Pure compile-time constant encoded as an injective canonical equality key.
    Value(CompactString),
    /// Expression produced no canonical equality key for a typed reason.
    NoKey(EvalFailure),
}

/// Iterative evaluation worklist item for [`eval_expr`].
#[derive(Clone, Copy)]
enum EvalWork<'a> {
    /// Evaluate `expr` and push one [`ConstVal`] onto the value stack.
    Expr(ExprRef<'a>),
    /// Pop one [`ConstVal`], apply `op`, and push the result.
    ApplyUnary(UnaryOp),
    /// Pop `(rhs, lhs)` (in stack order), apply `op`, and push the result.
    ApplyBin(Operator),
    /// Pop `count` elements from the value stack and assemble a [`ConstVal::Tuple`].
    BuildTuple(TupleCount),
}

/// Closed pop outcome for [`EvalWorkStack`].
enum NextEvalWork<'a> {
    /// Worklist is empty.
    Done,
    /// Next step to execute.
    Step(EvalWork<'a>),
}

/// Inline-first work stack for constant evaluation (0 heap bytes for depth `<= INLINE_EVAL_CAP`).
struct EvalWorkStack<'a> {
    /// Fixed-size inline stack slots.
    inline: [EvalWork<'a>; INLINE_EVAL_CAP],
    /// Active item count in `inline`.
    inline_len: EvalDepth,
    /// Spillover vector used only when active depth exceeds [`INLINE_EVAL_CAP`].
    spill: Vec<EvalWork<'a>>,
}

impl<'a> EvalWorkStack<'a> {
    /// Construct a work stack seeded with `root` at zero heap cost.
    #[inline]
    const fn new(root: ExprRef<'a>) -> Self {
        Self {
            inline: [EvalWork::Expr(root); INLINE_EVAL_CAP],
            inline_len: EvalDepth(1_usize),
            spill: Vec::new(),
        }
    }

    /// Push one evaluation work item.
    #[inline]
    fn push(&mut self, item: EvalWork<'a>) {
        if let Some(slot) = self.inline.get_mut(self.inline_len.0) {
            *slot = item;
            self.inline_len = EvalDepth(self.inline_len.0 + 1_usize);
        } else {
            self.spill.push(item);
        }
    }

    /// Queue tuple assembly followed by its child expressions in reverse order.
    fn push_tuple_exprs(&mut self, elts: &'a [Expr]) {
        self.push(EvalWork::BuildTuple(TupleCount(elts.len())));
        for elt in elts.iter().rev() {
            self.push(EvalWork::Expr(ExprRef::from(elt)));
        }
    }

    /// Pop the next evaluation work item in LIFO order.
    #[inline]
    fn pop(&mut self) -> NextEvalWork<'a> {
        if let Some(item) = self.spill.pop() {
            return NextEvalWork::Step(item);
        }
        let Some(prev) = self.inline_len.0.checked_sub(1_usize) else {
            return NextEvalWork::Done;
        };
        self.inline_len = EvalDepth(prev);
        match self.inline.get(prev).copied() {
            Some(item) => NextEvalWork::Step(item),
            None => NextEvalWork::Done,
        }
    }
}

/// Inline-first value stack for constant evaluation (0 heap bytes for depth `<= INLINE_EVAL_CAP`).
struct ConstValStack<'a> {
    /// Fixed-size inline value slots initialized with `ConstVal::None`.
    inline: [ConstVal<'a>; INLINE_EVAL_CAP],
    /// Active value count in `inline`.
    inline_len: EvalDepth,
    /// Spillover vector used only when active values exceed [`INLINE_EVAL_CAP`].
    spill: Vec<ConstVal<'a>>,
}

impl<'a> ConstValStack<'a> {
    /// Construct an empty value stack at zero heap cost.
    #[inline]
    const fn new() -> Self {
        Self {
            inline: [const { ConstVal::None }; INLINE_EVAL_CAP],
            inline_len: EvalDepth(0_usize),
            spill: Vec::new(),
        }
    }

    /// Total number of active values across inline and spillover storage.
    #[inline]
    const fn len(&self) -> EvalDepth {
        EvalDepth(self.inline_len.0 + self.spill.len())
    }

    /// Push one evaluated constant value.
    #[inline]
    fn push(&mut self, val: ConstVal<'a>) {
        if let Some(slot) = self.inline.get_mut(self.inline_len.0) {
            *slot = val;
            self.inline_len = EvalDepth(self.inline_len.0 + 1_usize);
        } else {
            self.spill.push(val);
        }
    }

    /// Pop the top evaluated constant value.
    #[inline]
    fn pop(&mut self) -> Result<ConstVal<'a>, EvalFailure> {
        if let Some(val) = self.spill.pop() {
            return Ok(val);
        }
        let prev = self
            .inline_len
            .0
            .checked_sub(1_usize)
            .ok_or(EvalFailure::NotConstant)?;
        self.inline_len = EvalDepth(prev);
        self.inline
            .get_mut(prev)
            .map(|slot| core::mem::replace(slot, ConstVal::None))
            .ok_or(EvalFailure::NotConstant)
    }

    /// Drain the top `count` values in FIFO order into a tuple element vector.
    fn drain_tuple(&mut self, count: TupleCount) -> Result<Vec<ConstVal<'a>>, EvalFailure> {
        let split = self
            .len()
            .0
            .checked_sub(count.0)
            .ok_or(EvalFailure::NotConstant)?;
        let mut elts = Vec::with_capacity(count.0);
        if split < self.inline_len.0 {
            if let Some(slice) = self.inline.get_mut(split..self.inline_len.0) {
                for slot in slice {
                    elts.push(core::mem::replace(slot, ConstVal::None));
                }
            }
            self.inline_len = EvalDepth(split);
            elts.append(&mut self.spill);
        } else {
            let spill_split = split.saturating_sub(self.inline_len.0);
            elts.extend(self.spill.drain(spill_split..));
        }
        Ok(elts)
    }
}

/// Iteratively evaluate `root` into a pure compile-time [`ConstVal`] with O(1) native stack.
fn eval_expr(root: ExprRef<'_>) -> Result<ConstVal<'_>, EvalFailure> {
    let mut work = EvalWorkStack::new(root);
    let mut values = ConstValStack::new();
    while let NextEvalWork::Step(step) = work.pop() {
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
            EvalWork::Expr(ExprRef::Tuple(tup)) => work.push_tuple_exprs(&tup.elts),
            EvalWork::Expr(other) => {
                values.push(facts_constant_arith::eval_leaf_expr(other)?);
            }
            EvalWork::ApplyUnary(op) => {
                let operand = values.pop()?;
                values.push(facts_constant_arith::apply_unary(op, operand)?);
            }
            EvalWork::ApplyBin(op) => {
                let rhs = values.pop()?;
                let lhs = values.pop()?;
                values.push(facts_constant_arith::apply_bin(op, lhs, &rhs)?);
            }
            EvalWork::BuildTuple(count) => {
                let elts = values.drain_tuple(count)?;
                values.push(ConstVal::Tuple(elts));
            }
        }
    }
    let result = values.pop()?;
    if values.len().0 != 0_usize {
        return Err(EvalFailure::NotConstant);
    }
    Ok(result)
}

/// Outcome of writing `SyntaxProperty::ConstantKey` directly into a reusable UTF-8 buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ConstantWriteOutcome {
    /// Canonical key written into caller's buffer.
    Written,
    /// Expression produced no canonical equality key for a typed reason.
    NoKey(EvalFailure),
}

/// Evaluate and write `SyntaxProperty::ConstantKey` into `out` (zero scratch allocs for scalar literals).
pub(super) fn write_constant_key(
    node: AnyNodeRef<'_>,
    out: &mut TextScratch,
) -> ConstantWriteOutcome {
    out.0.clear();
    let Some(expr) = node.as_expr_ref() else {
        return ConstantWriteOutcome::NoKey(EvalFailure::NotConstant);
    };
    if !matches!(
        expr,
        ExprRef::UnaryOp(_) | ExprRef::BinOp(_) | ExprRef::Tuple(_)
    ) {
        let val = match facts_constant_arith::eval_leaf_expr(expr) {
            Ok(val) => val,
            Err(reason) => return ConstantWriteOutcome::NoKey(reason),
        };
        return match facts_constant_encode::encode_scalar_into(&val, out) {
            Ok(()) => ConstantWriteOutcome::Written,
            Err(reason) => ConstantWriteOutcome::NoKey(reason),
        };
    }
    let val = match eval_expr(expr) {
        Ok(val) => val,
        Err(reason) => return ConstantWriteOutcome::NoKey(reason),
    };
    match facts_constant_encode::encode_constant_key_into(&val, out) {
        Ok(()) => ConstantWriteOutcome::Written,
        Err(reason) => ConstantWriteOutcome::NoKey(reason),
    }
}

/// Evaluate `SyntaxProperty::ConstantKey` with a structured [`ConstantEvalOutcome`].
pub(super) fn evaluate_constant_key(node: AnyNodeRef<'_>) -> ConstantEvalOutcome {
    let mut out = TextScratch(String::new());
    match write_constant_key(node, &mut out) {
        ConstantWriteOutcome::Written => ConstantEvalOutcome::Value(out.0.into()),
        ConstantWriteOutcome::NoKey(reason) => ConstantEvalOutcome::NoKey(reason),
    }
}

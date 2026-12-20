//! Forward-order short-circuiting compiler from arbitrary `Scalar` boolean trees into linear
//! `(op, on_true, on_false)` bytecode instructions inside `FlatChecks`.
use super::super::schema::{BranchTarget, Check, FlatBinder, FlatCheck, FlatChecks};
use super::bind;
use crate::compare::schema::ScalarCell;
use crate::compare::types::{Comparator, Membership, PredicateOutcome, Scalar};
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::{CellKind, CellWord};

/// Internal target during forward-order emission before backpatching branch placeholders.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DraftTarget {
    /// Jump to already-emitted instruction `pc` (relative to the draft slice).
    Jump(u16),
    /// Predicate held.
    Hold,
    /// Predicate failed.
    Fail,
    /// Unresolved forward jump placeholder patched once the following sub-expression starts.
    Patch(u16),
}

/// Control-flow edges for emitting a `Scalar::Member` disjunction.
#[derive(Clone, Copy)]
struct BranchEdges {
    /// Target when the expression holds.
    on_true: DraftTarget,
    /// Target when the expression fails.
    on_false: DraftTarget,
}

/// Outcome of attempting to lower a `Scalar::Member` into flat equality checks.
enum MemberCompile {
    /// Lowered into draft instructions directly.
    Emitted,
    /// Constant-folded to an immediate target with zero instructions.
    Folded(DraftTarget),
    /// Not eligible for flat equality lowering; keep as `ScalarText`.
    Unsupported,
}
/// Unresolved instruction buffered while compiling one compound `Scalar` tree.
struct DraftCheck<'expr, C> {
    /// Leaf operation evaluated on the current row tuple.
    op: Check<'expr, C>,
    /// Target when `op` holds.
    on_true: DraftTarget,
    /// Target when `op` fails.
    on_false: DraftTarget,
}

/// Reason forward-order bytecode emission exceeded `u16` jump range.
struct JumpOverflow;

/// Patch every occurrence of `placeholder` in `draft[start..end]` to `replacement`.
fn patch_range<C>(
    draft: &mut [DraftCheck<'_, C>],
    start: usize,
    end: usize,
    placeholder: DraftTarget,
    replacement: DraftTarget,
) {
    let Some(slice) = draft.get_mut(start..end) else {
        return;
    };
    for instr in slice {
        if instr.on_true == placeholder {
            instr.on_true = replacement;
        }
        if instr.on_false == placeholder {
            instr.on_false = replacement;
        }
    }
}

/// Rewrite every `BranchTarget::Hold` in `out[start..end]` to `BranchTarget::Jump(next_pc)`.
pub(super) fn chain_hold_to_next<C>(
    out: &mut FlatChecks<'_, C>,
    start: usize,
    end: usize,
    next_pc: u16,
) {
    if start >= end {
        return;
    }
    let slice = if out.wide.is_empty() {
        out.slots.get_mut(start..end)
    } else {
        out.wide.get_mut(start..end)
    };
    let Some(slice) = slice else {
        return;
    };
    let target = BranchTarget::Jump(next_pc);
    for instr in slice {
        if instr.on_true == BranchTarget::Hold {
            instr.on_true = target;
        }
        if instr.on_false == BranchTarget::Hold {
            instr.on_false = target;
        }
    }
}

/// Append one compiled single-leaf check to `out`, chaining any previous conjunct's `Hold` exits.
pub(super) fn append_leaf<'expr, C>(
    out: &mut FlatChecks<'expr, C>,
    prev_start: &mut usize,
    check: Check<'expr, C>,
) {
    let next_start = out.len();
    if let Ok(next_pc) = u16::try_from(next_start) {
        chain_hold_to_next(out, *prev_start, next_start, next_pc);
    }
    *prev_start = next_start;
    bind::push_check(out, FlatCheck::leaf(check));
}

/// Compile one `Scalar` leaf (comparison, flag column, or `MemberSet`) into a `Check`.
fn compile_leaf<'a, 'expr, C>(
    binder: &FlatBinder<'a, C>,
    expr: &'expr Scalar,
) -> Option<Check<'expr, C>>
where
    'a: 'expr,
    C: ColumnRead,
{
    match expr {
        Scalar::Column(src, col, CellKind::Flag) => Some(binder.cursor(*src, *col).map_or(
            Check::ScalarText(expr),
            |bound| Check::EqCK {
                src: *src,
                col: bound,
                val: CellWord::from(1_u64),
            },
        )),
        Scalar::Column(src, col, _) => Some(
            binder
                .cursor(*src, *col)
                .map_or(Check::ScalarText(expr), |_bound| Check::AlwaysFails),
        ),
        Scalar::Compare(op, left, right) => Some(binder.compile_compare(*op, left, right, expr)),
        Scalar::MemberSet(left, vk, set, membership) => {
            if let Scalar::Column(src, col, ck) = left.as_ref()
                && ck == vk
                && let Some(bound_col) = binder.cursor(*src, *col)
            {
                Some(match membership {
                    Membership::Inside => Check::InSet {
                        src: *src,
                        col: bound_col,
                        set,
                    },
                    Membership::Outside => Check::NotInSet {
                        src: *src,
                        col: bound_col,
                        set,
                    },
                    Membership::OutsidePresent => Check::NotEqSet {
                        src: *src,
                        col: bound_col,
                        set,
                    },
                })
            } else {
                Some(Check::ScalarText(expr))
            }
        }
        Scalar::Test(..) | Scalar::RejectedPattern(..) | Scalar::Call(..) => {
            Some(Check::ScalarText(expr))
        }
        Scalar::Value(..)
        | Scalar::And(..)
        | Scalar::Or(..)
        | Scalar::Not(_)
        | Scalar::Member(..) => None,
    }
}

/// Compile a homogeneous `Scalar::Member(col, items, Inside|Outside)` as a chain of `EqCC`/`EqCK`.
fn try_compile_member<'a, 'expr, C>(
    binder: &FlatBinder<'a, C>,
    left: &'expr Scalar,
    items: &'expr [Scalar],
    membership: Membership,
    edges: BranchEdges,
    draft: &mut Vec<DraftCheck<'expr, C>>,
    next_patch: &mut u16,
) -> MemberCompile
where
    'a: 'expr,
    C: ColumnRead,
{
    if !matches!(membership, Membership::Inside | Membership::Outside) {
        return MemberCompile::Unsupported;
    }
    let Scalar::Column(_, _, ck) = left else {
        return MemberCompile::Unsupported;
    };
    if *ck == CellKind::File {
        return MemberCompile::Unsupported;
    }
    let (hit_target, miss_target) = if membership == Membership::Inside {
        (edges.on_true, edges.on_false)
    } else {
        (edges.on_false, edges.on_true)
    };
    if items.is_empty() {
        return MemberCompile::Folded(miss_target);
    }
    let mut checks = Vec::with_capacity(items.len());
    for item in items {
        let Some(check) = binder
            .compile_col_col(Comparator::Equal, left, item)
            .or_else(|| binder.compile_col_val(Comparator::Equal, left, item))
        else {
            return MemberCompile::Unsupported;
        };
        checks.push(check);
    }
    let mut prev_start = draft.len();
    let mut prev_patch: Option<DraftTarget> = None;
    let last_idx = checks.len() - 1;
    for (idx, op) in checks.into_iter().enumerate() {
        let cur_start = draft.len();
        if let Some(pending) = prev_patch {
            let Ok(jump_pc) = u16::try_from(cur_start) else {
                return MemberCompile::Unsupported;
            };
            patch_range(
                draft,
                prev_start,
                cur_start,
                pending,
                DraftTarget::Jump(jump_pc),
            );
        }
        prev_start = cur_start;
        let false_edge = if idx == last_idx {
            prev_patch = None;
            miss_target
        } else {
            let patch = DraftTarget::Patch(*next_patch);
            let Some(next) = next_patch.checked_add(1) else {
                return MemberCompile::Unsupported;
            };
            *next_patch = next;
            prev_patch = Some(patch);
            patch
        };
        draft.push(DraftCheck {
            op,
            on_true: hit_target,
            on_false: false_edge,
        });
    }
    MemberCompile::Emitted
}

/// Whether a binary short-circuiting connective continues on `true` (`And`) or on `false` (`Or`).
#[derive(Clone, Copy)]
enum Connective {
    /// Short-circuit to `on_false` when LHS fails; continue to RHS when LHS holds.
    And,
    /// Short-circuit to `on_true` when LHS holds; continue to RHS when LHS fails.
    Or,
}

/// Emit a short-circuiting `And` or `Or` pair into `draft` in forward order.
fn emit_connective<'a, 'expr, C>(
    binder: &FlatBinder<'a, C>,
    kind: Connective,
    pair: (&'expr Scalar, &'expr Scalar),
    edges: BranchEdges,
    draft: &mut Vec<DraftCheck<'expr, C>>,
    next_patch: &mut u16,
) -> Result<Option<DraftTarget>, JumpOverflow>
where
    'a: 'expr,
    C: ColumnRead,
{
    let patch = DraftTarget::Patch(*next_patch);
    *next_patch = next_patch.checked_add(1).ok_or(JumpOverflow)?;
    let left_start = draft.len();
    let left_edges = match kind {
        Connective::And => BranchEdges {
            on_true: patch,
            on_false: edges.on_false,
        },
        Connective::Or => BranchEdges {
            on_true: edges.on_true,
            on_false: patch,
        },
    };
    if let Some(folded) = emit_draft(binder, pair.0, left_edges, draft, next_patch)? {
        if folded == patch {
            return emit_draft(binder, pair.1, edges, draft, next_patch);
        }
        return Ok(Some(folded));
    }
    let right_start = draft.len();
    if let Some(folded) = emit_draft(binder, pair.1, edges, draft, next_patch)? {
        patch_range(draft, left_start, right_start, patch, folded);
    } else {
        let jump = DraftTarget::Jump(u16::try_from(right_start).map_err(|_overflow| JumpOverflow)?);
        patch_range(draft, left_start, right_start, patch, jump);
    }
    Ok(None)
}

/// Emit `expr` into `draft` in forward order; returns `Some(target)` when constant-folded with 0 instructions.
fn emit_draft<'a, 'expr, C>(
    binder: &FlatBinder<'a, C>,
    expr: &'expr Scalar,
    edges: BranchEdges,
    draft: &mut Vec<DraftCheck<'expr, C>>,
    next_patch: &mut u16,
) -> Result<Option<DraftTarget>, JumpOverflow>
where
    'a: 'expr,
    C: ColumnRead,
{
    match expr {
        Scalar::Value(kind, word) => {
            if PredicateOutcome::from(ScalarCell(*kind, *word)) == PredicateOutcome::Holds {
                Ok(Some(edges.on_true))
            } else {
                Ok(Some(edges.on_false))
            }
        }
        Scalar::Not(inner) => emit_draft(
            binder,
            inner,
            BranchEdges {
                on_true: edges.on_false,
                on_false: edges.on_true,
            },
            draft,
            next_patch,
        ),
        Scalar::And(left, right) => emit_connective(
            binder,
            Connective::And,
            (left, right),
            edges,
            draft,
            next_patch,
        ),
        Scalar::Or(left, right) => emit_connective(
            binder,
            Connective::Or,
            (left, right),
            edges,
            draft,
            next_patch,
        ),
        Scalar::Member(left, items, membership) => {
            match try_compile_member(binder, left, items, *membership, edges, draft, next_patch) {
                MemberCompile::Emitted => Ok(None),
                MemberCompile::Folded(target) => Ok(Some(target)),
                MemberCompile::Unsupported => {
                    draft.push(DraftCheck {
                        op: Check::ScalarText(expr),
                        on_true: edges.on_true,
                        on_false: edges.on_false,
                    });
                    Ok(None)
                }
            }
        }
        Scalar::Column(..)
        | Scalar::Compare(..)
        | Scalar::MemberSet(..)
        | Scalar::Test(..)
        | Scalar::RejectedPattern(..)
        | Scalar::Call(..) => {
            let op = compile_leaf(binder, expr).unwrap_or(Check::ScalarText(expr));
            draft.push(DraftCheck {
                op,
                on_true: edges.on_true,
                on_false: edges.on_false,
            });
            Ok(None)
        }
    }
}

/// Compile an arbitrary `Scalar` predicate tree and chain it onto `out` as a conjunct.
pub(super) fn append_expr<'a, 'expr, C>(
    binder: &FlatBinder<'a, C>,
    expr: &'expr Scalar,
    out: &mut FlatChecks<'expr, C>,
    prev_start: &mut usize,
) where
    'a: 'expr,
    C: ColumnRead,
{
    if let Scalar::Value(kind, word) = expr {
        if PredicateOutcome::from(ScalarCell(*kind, *word)) != PredicateOutcome::Holds {
            append_leaf(out, prev_start, Check::AlwaysFails);
        }
        return;
    }
    if let Some(leaf) = compile_leaf(binder, expr) {
        append_leaf(out, prev_start, leaf);
        return;
    }
    let mut draft = Vec::new();
    let mut next_patch = 0_u16;
    let Ok(folded) = emit_draft(
        binder,
        expr,
        BranchEdges {
            on_true: DraftTarget::Hold,
            on_false: DraftTarget::Fail,
        },
        &mut draft,
        &mut next_patch,
    ) else {
        append_leaf(out, prev_start, Check::ScalarText(expr));
        return;
    };
    if let Some(target) = folded {
        if target == DraftTarget::Fail {
            append_leaf(out, prev_start, Check::AlwaysFails);
        }
        return;
    }
    let base_start = out.len();
    let Ok(base_pc) = u16::try_from(base_start) else {
        append_leaf(out, prev_start, Check::ScalarText(expr));
        return;
    };
    let Ok(draft_len) = u16::try_from(draft.len()) else {
        append_leaf(out, prev_start, Check::ScalarText(expr));
        return;
    };
    if base_pc.checked_add(draft_len).is_none() {
        append_leaf(out, prev_start, Check::ScalarText(expr));
        return;
    }
    chain_hold_to_next(out, *prev_start, base_start, base_pc);
    *prev_start = base_start;
    let resolve = |target: DraftTarget| -> BranchTarget {
        match target {
            DraftTarget::Jump(rel) => BranchTarget::Jump(base_pc + rel),
            DraftTarget::Hold => BranchTarget::Hold,
            DraftTarget::Fail | DraftTarget::Patch(_) => BranchTarget::Fail,
        }
    };
    for instr in draft {
        bind::push_check(
            out,
            FlatCheck {
                op: instr.op,
                on_true: resolve(instr.on_true),
                on_false: resolve(instr.on_false),
            },
        );
    }
}

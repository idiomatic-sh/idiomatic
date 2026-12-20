//! Zero-allocation binding of precompiled `SelectPlan` check and projection specs.
use super::super::schema::{
    Check, CompiledChecksRequest, FlatBinder, FlatCheck, FlatChecks, FlatCol, FlatProj,
    FlatProjection, FlatProjs, INLINE_FLAT, SkipColumn, SkipPredicate,
};
use super::program;
use crate::compare::types::{Comparator, Membership, Scalar, WholeNumber};
use crate::operator_catalog::collections::operators::select::types::{
    CheckEntry, ColRef, CompiledCheckSpec, CompiledProjSpec, ConjunctPath, CrossCheckKind,
};
use crate::steps::types::SourceOrdinal;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, Count, DirectSlice};
use ryo_tree::tree_read::types::Presence;

/// Reverse an ordering comparator when swapping its operands.
const fn flip_op(op: Comparator) -> Comparator {
    match op {
        Comparator::Less => Comparator::Greater,
        Comparator::LessOrEqual => Comparator::GreaterOrEqual,
        Comparator::Greater => Comparator::Less,
        Comparator::GreaterOrEqual => Comparator::LessOrEqual,
        Comparator::Equal => Comparator::Equal,
        Comparator::NotEqual => Comparator::NotEqual,
    }
}

/// Append one compiled check into stack-inline `FlatChecks`, spilling only beyond `INLINE_FLAT`.
#[inline]
pub(super) fn push_check<'a, C>(out: &mut FlatChecks<'a, C>, check: FlatCheck<'a, C>) {
    if !out.wide.is_empty() {
        out.wide.push(check);
        return;
    }
    let used = usize::from(out.len);
    if let Some(slot) = out.slots.get_mut(used) {
        *slot = check;
        out.len = Count::from(used + 1_usize);
        return;
    }
    out.wide.reserve(INLINE_FLAT * 2_usize);
    out.wide.extend_from_slice(&out.slots);
    out.wide.push(check);
}

/// Append one compiled projection into stack-inline `FlatProjs`, spilling only beyond `INLINE_FLAT`.
#[inline]
pub(super) fn push_proj<'a, C>(out: &mut FlatProjs<'a, C>, proj: FlatProj<'a, C>) {
    if !out.wide.is_empty() {
        out.wide.push(proj);
        return;
    }
    let used = usize::from(out.len);
    if let Some(slot) = out.slots.get_mut(used) {
        *slot = proj;
        out.len = Count::from(used + 1_usize);
        return;
    }
    out.wide.reserve(INLINE_FLAT * 2_usize);
    out.wide.extend_from_slice(&out.slots);
    out.wide.push(proj);
}

/// Follow a bit-encoded `ConjunctPath` down `Scalar::And` from `root` with zero allocations.
fn resolve_conjunct(root: &Scalar, path: ConjunctPath) -> Option<&Scalar> {
    let mut current = root;
    for hop in 0_u8..path.depth.0 {
        let Scalar::And(left, right) = current else {
            return None;
        };
        current = if ((path.bits.0 >> u32::from(hop)) & 1_u64) == 0_u64 {
            left
        } else {
            right
        };
    }
    Some(current)
}

impl<'a, C> FlatBinder<'a, C>
where
    C: ColumnRead,
{
    /// Resolve a pre-bound column accessor from `columns[source][col]`, hoisting contiguous slices.
    pub(super) fn cursor(
        &self,
        source: SourceOrdinal,
        col: ColumnNumber,
    ) -> Option<FlatCol<'a, C>> {
        let Ok(col_idx) = usize::try_from(u32::from(col)) else {
            return None;
        };
        let bound = self.columns.get(usize::from(source))?.get(col_idx)?;
        Some(match bound.direct_slice() {
            DirectSlice::Contiguous(slice) => FlatCol::Slice(slice),
            DirectSlice::Translated => FlatCol::Cursor(bound),
        })
    }

    /// Compile a same-kind column-to-column comparison into a `Check`, if eligible.
    pub(super) fn compile_col_col<'expr>(
        &self,
        op: Comparator,
        left: &'expr Scalar,
        right: &'expr Scalar,
    ) -> Option<Check<'expr, C>>
    where
        'a: 'expr,
    {
        let (Scalar::Column(ls, lc, lk), Scalar::Column(rs, rc, rk)) = (left, right) else {
            return None;
        };
        if lk != rk {
            return None;
        }
        let (left_col, right_col) = (self.cursor(*ls, *lc)?, self.cursor(*rs, *rc)?);
        match op {
            Comparator::Equal => Some(Check::EqCC {
                left_src: *ls,
                left_col,
                right_src: *rs,
                right_col,
            }),
            Comparator::NotEqual => Some(Check::NeCC {
                left_src: *ls,
                left_col,
                right_src: *rs,
                right_col,
            }),
            Comparator::Less
            | Comparator::LessOrEqual
            | Comparator::Greater
            | Comparator::GreaterOrEqual => match lk {
                CellKind::Number => Some(Check::SignedCC {
                    op,
                    left_src: *ls,
                    left_col,
                    right_src: *rs,
                    right_col,
                }),
                CellKind::Node | CellKind::Span => Some(Check::UnsignedCC {
                    op,
                    left_src: *ls,
                    left_col,
                    right_src: *rs,
                    right_col,
                }),
                CellKind::Symbol | CellKind::File | CellKind::Flag => None,
            },
        }
    }

    /// Compile a same-kind column-to-constant comparison into a `Check`, if eligible.
    pub(super) fn compile_col_val<'expr>(
        &self,
        op: Comparator,
        left: &'expr Scalar,
        right: &'expr Scalar,
    ) -> Option<Check<'expr, C>>
    where
        'a: 'expr,
    {
        for (col_side, val_side, norm_op) in [(left, right, op), (right, left, flip_op(op))] {
            let (Scalar::Column(src, col, ck), Scalar::Value(vk, val)) = (col_side, val_side)
            else {
                continue;
            };
            if ck != vk {
                continue;
            }
            if u64::from(*val) == u64::MAX {
                if *ck != CellKind::File {
                    return Some(Check::AlwaysFails);
                }
                continue;
            }
            let Some(bound_col) = self.cursor(*src, *col) else {
                continue;
            };
            match norm_op {
                Comparator::Equal
                    if matches!(
                        ck,
                        CellKind::Symbol
                            | CellKind::Number
                            | CellKind::Node
                            | CellKind::Span
                            | CellKind::Flag
                    ) =>
                {
                    return Some(Check::EqCK {
                        src: *src,
                        col: bound_col,
                        val: *val,
                    });
                }
                Comparator::NotEqual
                    if matches!(
                        ck,
                        CellKind::Symbol
                            | CellKind::Number
                            | CellKind::Node
                            | CellKind::Span
                            | CellKind::Flag
                    ) =>
                {
                    return Some(Check::NeCK {
                        src: *src,
                        col: bound_col,
                        val: *val,
                    });
                }
                Comparator::Less
                | Comparator::LessOrEqual
                | Comparator::Greater
                | Comparator::GreaterOrEqual => match ck {
                    CellKind::Number => {
                        return Some(Check::SignedCK {
                            op: norm_op,
                            src: *src,
                            col: bound_col,
                            val: WholeNumber::from(u64::from(*val).cast_signed()),
                        });
                    }
                    CellKind::Node | CellKind::Span => {
                        return Some(Check::UnsignedCK {
                            op: norm_op,
                            src: *src,
                            col: bound_col,
                            val: *val,
                        });
                    }
                    CellKind::Symbol | CellKind::File | CellKind::Flag => {}
                },
                Comparator::Equal | Comparator::NotEqual => {}
            }
        }
        None
    }

    /// Compile one comparison `Scalar::Compare(op, left, right)` into a `Check`.
    pub(super) fn compile_compare<'expr>(
        &self,
        op: Comparator,
        left: &'expr Scalar,
        right: &'expr Scalar,
        original: &'expr Scalar,
    ) -> Check<'expr, C>
    where
        'a: 'expr,
    {
        self.compile_col_col(op, left, right)
            .or_else(|| self.compile_col_val(op, left, right))
            .unwrap_or(Check::ScalarText(original))
    }

    /// Bind a precompiled `MemberSet` check spec by borrowing its `SymbolSet` via `path`.
    fn bind_member_set<'expr>(
        &self,
        membership: Membership,
        path: ConjunctPath,
        target: ColRef,
        root: &'expr Scalar,
    ) -> Option<Check<'expr, C>>
    where
        'a: 'expr,
    {
        let expr = resolve_conjunct(root, path)?;
        let Some(bound) = self.cursor(target.src, target.col) else {
            return Some(Check::ScalarText(expr));
        };
        let Scalar::MemberSet(_, _, set, _) = expr else {
            return Some(Check::ScalarText(expr));
        };
        Some(match membership {
            Membership::Inside => Check::InSet {
                src: target.src,
                col: bound,
                set,
            },
            Membership::Outside => Check::NotInSet {
                src: target.src,
                col: bound,
                set,
            },
            Membership::OutsidePresent => Check::NotEqSet {
                src: target.src,
                col: bound,
                set,
            },
        })
    }

    /// Bind a two-column comparison spec to opened cursors, returning `None` if a column is missing.
    fn bind_col_col_spec(&self, spec: CompiledCheckSpec) -> Option<Check<'a, C>> {
        let pair = |lhs: ColRef, rhs: ColRef| {
            Some((
                self.cursor(lhs.src, lhs.col)?,
                self.cursor(rhs.src, rhs.col)?,
            ))
        };
        match spec {
            CompiledCheckSpec::EqCC(lhs, rhs) => {
                let (left_col, right_col) = pair(lhs, rhs)?;
                Some(Check::EqCC {
                    left_src: lhs.src,
                    left_col,
                    right_src: rhs.src,
                    right_col,
                })
            }
            CompiledCheckSpec::NeCC(lhs, rhs) => {
                let (left_col, right_col) = pair(lhs, rhs)?;
                Some(Check::NeCC {
                    left_src: lhs.src,
                    left_col,
                    right_src: rhs.src,
                    right_col,
                })
            }
            CompiledCheckSpec::SignedCC(op, lhs, rhs) => {
                let (left_col, right_col) = pair(lhs, rhs)?;
                Some(Check::SignedCC {
                    op,
                    left_src: lhs.src,
                    left_col,
                    right_src: rhs.src,
                    right_col,
                })
            }
            CompiledCheckSpec::UnsignedCC(op, lhs, rhs) => {
                let (left_col, right_col) = pair(lhs, rhs)?;
                Some(Check::UnsignedCC {
                    op,
                    left_src: lhs.src,
                    left_col,
                    right_src: rhs.src,
                    right_col,
                })
            }
            CompiledCheckSpec::EqCK(..)
            | CompiledCheckSpec::NeCK(..)
            | CompiledCheckSpec::InSet(..)
            | CompiledCheckSpec::NotInSet(..)
            | CompiledCheckSpec::NotEqSet(..)
            | CompiledCheckSpec::SignedCK(..)
            | CompiledCheckSpec::UnsignedCK(..)
            | CompiledCheckSpec::FlagCol(..)
            | CompiledCheckSpec::AlwaysFails
            | CompiledCheckSpec::ExprTree
            | CompiledCheckSpec::ScalarText => None,
        }
    }

    /// Append one precompiled `CheckEntry` to `out`, compiling `ExprTree` directly into branch-target bytecode.
    fn append_one_check<'expr>(
        &self,
        entry: CheckEntry,
        root: &'expr Scalar,
        out: &mut FlatChecks<'expr, C>,
        prev_start: &mut usize,
    ) where
        'a: 'expr,
    {
        let scalar_leaf = || resolve_conjunct(root, entry.path).map(Check::ScalarText);
        let leaf = match entry.spec {
            CompiledCheckSpec::EqCC(..)
            | CompiledCheckSpec::NeCC(..)
            | CompiledCheckSpec::SignedCC(..)
            | CompiledCheckSpec::UnsignedCC(..) => {
                self.bind_col_col_spec(entry.spec).or_else(scalar_leaf)
            }
            CompiledCheckSpec::EqCK(target, val) => self
                .cursor(target.src, target.col)
                .map(|col| Check::EqCK {
                    src: target.src,
                    col,
                    val,
                })
                .or_else(scalar_leaf),
            CompiledCheckSpec::NeCK(target, val) => self
                .cursor(target.src, target.col)
                .map(|col| Check::NeCK {
                    src: target.src,
                    col,
                    val,
                })
                .or_else(scalar_leaf),
            CompiledCheckSpec::FlagCol(target) => self
                .cursor(target.src, target.col)
                .map(|col| Check::EqCK {
                    src: target.src,
                    col,
                    val: CellWord::from(1_u64),
                })
                .or_else(scalar_leaf),
            CompiledCheckSpec::InSet(target) => {
                self.bind_member_set(Membership::Inside, entry.path, target, root)
            }
            CompiledCheckSpec::NotInSet(target) => {
                self.bind_member_set(Membership::Outside, entry.path, target, root)
            }
            CompiledCheckSpec::NotEqSet(target) => {
                self.bind_member_set(Membership::OutsidePresent, entry.path, target, root)
            }
            CompiledCheckSpec::SignedCK(op, target, val) => self
                .cursor(target.src, target.col)
                .map(|col| Check::SignedCK {
                    op,
                    src: target.src,
                    col,
                    val,
                })
                .or_else(scalar_leaf),
            CompiledCheckSpec::UnsignedCK(op, target, val) => self
                .cursor(target.src, target.col)
                .map(|col| Check::UnsignedCK {
                    op,
                    src: target.src,
                    col,
                    val,
                })
                .or_else(scalar_leaf),
            CompiledCheckSpec::AlwaysFails => Some(Check::AlwaysFails),
            CompiledCheckSpec::ExprTree => {
                if let Some(expr) = resolve_conjunct(root, entry.path) {
                    program::append_expr(self, expr, out, prev_start);
                }
                return;
            }
            CompiledCheckSpec::ScalarText => scalar_leaf(),
        };
        if let Some(check) = leaf {
            program::append_leaf(out, prev_start, check);
        }
    }

    /// Bind a [`CompiledChecksRequest`] into stack-inline `FlatChecks`.
    pub(super) fn bind_compiled_checks<'expr>(
        &self,
        request: CompiledChecksRequest<'_, 'expr>,
    ) -> FlatChecks<'expr, C>
    where
        'a: 'expr,
    {
        let mut out = FlatChecks::default();
        let mut prev_start = 0_usize;
        match request {
            CompiledChecksRequest::Entries { entries, root } => {
                for &entry in entries {
                    self.append_one_check(entry, root, &mut out, &mut prev_start);
                }
            }
            CompiledChecksRequest::Tagged {
                specs,
                skip_bucket,
                skip_pred,
                root,
            } => {
                for &tagged in specs {
                    if let SkipColumn::Column(b_col) = skip_bucket
                        && tagged.bucket_col == Some(b_col)
                    {
                        continue;
                    }
                    if let SkipPredicate::Index(idx) = skip_pred
                        && tagged.pred_index == idx
                    {
                        continue;
                    }
                    self.append_one_check(tagged.entry, root, &mut out, &mut prev_start);
                }
            }
            CompiledChecksRequest::Cross {
                specs,
                elide_primary,
                elide_file,
                root,
            } => {
                for &spec in specs {
                    let skip = match spec.kind {
                        CrossCheckKind::General => false,
                        CrossCheckKind::FileEq => elide_file == Presence::Present,
                        CrossCheckKind::PrimaryEq => elide_primary == Presence::Present,
                        CrossCheckKind::PrimaryFileEq => {
                            elide_primary == Presence::Present || elide_file == Presence::Present
                        }
                    };
                    if !skip {
                        self.append_one_check(spec.entry, root, &mut out, &mut prev_start);
                    }
                }
            }
        }
        out
    }

    /// Bind precompiled output projection specs into stack-inline `FlatProjs`.
    pub(super) fn bind_compiled_projections<'expr>(
        &self,
        values: &'expr [Scalar],
        specs: &[CompiledProjSpec],
    ) -> FlatProjs<'expr, C>
    where
        'a: 'expr,
    {
        let mut out = FlatProjs::default();
        for (idx, &spec) in specs.iter().enumerate() {
            let proj = match spec {
                CompiledProjSpec::Column { src, col } => self.cursor(src, col).map_or_else(
                    || {
                        values.get(idx).map_or(
                            FlatProj(FlatProjection::Value(CellWord::from(u64::MAX))),
                            FlatProj::from,
                        )
                    },
                    |bound_col| {
                        FlatProj(FlatProjection::Column {
                            src,
                            col: bound_col,
                        })
                    },
                ),
                CompiledProjSpec::Value(word) => FlatProj(FlatProjection::Value(word)),
                CompiledProjSpec::Fallback(expr_idx) => values.get(usize::from(expr_idx)).map_or(
                    FlatProj(FlatProjection::Value(CellWord::from(u64::MAX))),
                    FlatProj::from,
                ),
            };
            push_proj(&mut out, proj);
        }
        out
    }
}

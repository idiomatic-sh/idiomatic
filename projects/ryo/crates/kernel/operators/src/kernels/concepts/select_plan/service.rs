//! Per-step static `Select` plan compilation.
use super::schema::{
    ALL_COLUMNS_MASK, CachedCandidate, CachedCrossEq, CandidateKind, CandidateRank, CheckEntry,
    ColRef, ColumnMask, CompiledCheckSpec, CompiledPairPlan, CompiledProjList, CompiledProjSpec,
    CompiledSelectPlan, ConjunctPath, CrossCheckKind, CrossCheckSpec, DomainTier, FileOnlyCross,
    INLINE_PROJ_SPECS, SelectPlanState, SingleCheckList, TaggedCheckSpec,
};
use crate::compare::schema::ScalarCell;
use crate::compare::service::verdict;
use crate::compare::types::{Comparator, Membership, PredicateOutcome, Scalar, WholeNumber};
use crate::kernels::concepts::recipe::types::StepRecipe;
use crate::operator_catalog::collections::operators::select::types::{Candidates, Selection};
use crate::operator_catalog::concepts::select_execution::service::{
    ColumnWordsMatch, Fallibility, SourceMask, column_symbol_constraint, has_fallible,
    single_source_candidate, source_mask,
};
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use ryo_table::{CellKind, CellWord, ColumnNumber, Count};
use ryo_tree::Presence;

/// Flattened `Scalar` conjunct paired with its bit-encoded path from `select.condition`.
#[derive(Clone, Copy)]
struct LocatedConjunct<'a> {
    /// Borrowed conjunct expression.
    expr: &'a Scalar,
    /// Bit-encoded path down `Scalar::And` from root.
    path: ConjunctPath,
}

/// Whether `CellKind::File` output columns are elided during deduplication.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FileElision {
    /// Elide `CellKind::File` columns (`PairPhase::SingleFileClean`).
    ElideFile,
    /// Retain `CellKind::File` columns (`SingleFile` / `CrossFile`).
    KeepFile,
}

/// Accumulate logical column ordinals of `ordinal` referenced by `expr` into `mask`.
fn mark_expr_columns(expr: &Scalar, ordinal: SourceOrdinal, mask: &mut ColumnMask) {
    match expr {
        Scalar::Column(src, col, _) if *src == ordinal => {
            let idx = u32::from(*col);
            if idx < u64::BITS {
                mask.0 |= 1_u64 << idx;
            } else {
                *mask = ALL_COLUMNS_MASK;
            }
        }
        Scalar::Column(..) | Scalar::Value(..) => {}
        Scalar::Compare(_, left, right) | Scalar::And(left, right) | Scalar::Or(left, right) => {
            mark_expr_columns(left, ordinal, mask);
            mark_expr_columns(right, ordinal, mask);
        }
        Scalar::Not(inner) | Scalar::MemberSet(inner, ..) | Scalar::Test(_, inner, _) => {
            mark_expr_columns(inner, ordinal, mask);
        }
        Scalar::Member(left, items, _) => {
            mark_expr_columns(left, ordinal, mask);
            for item in items {
                mark_expr_columns(item, ordinal, mask);
            }
        }
        Scalar::RejectedPattern(_, _, args) | Scalar::Call(_, args) => {
            for arg in args {
                mark_expr_columns(arg, ordinal, mask);
            }
        }
    }
}

/// Bitmask of logical columns of `ordinal` referenced anywhere in `condition` or `values`.
pub(crate) fn used_column_mask(
    condition: &Scalar,
    values: &[Scalar],
    ordinal: SourceOrdinal,
) -> ColumnMask {
    let mut mask = ColumnMask(0);
    mark_expr_columns(condition, ordinal, &mut mask);
    for value in values {
        mark_expr_columns(value, ordinal, &mut mask);
    }
    mask
}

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

/// Zero-allocation recursive check for any top-level inequality conjunct eligible for sorted-band.
pub(crate) fn has_band_inequality(expr: &Scalar) -> Presence {
    match expr {
        Scalar::And(left, right) => {
            if has_band_inequality(left) == Presence::Present
                || has_band_inequality(right) == Presence::Present
            {
                Presence::Present
            } else {
                Presence::Absent
            }
        }
        Scalar::Compare(
            Comparator::Less
            | Comparator::LessOrEqual
            | Comparator::Greater
            | Comparator::GreaterOrEqual,
            ..,
        ) => Presence::Present,
        Scalar::Column(..)
        | Scalar::Value(..)
        | Scalar::Compare(Comparator::Equal | Comparator::NotEqual, ..)
        | Scalar::Or(..)
        | Scalar::Not(_)
        | Scalar::Member(..)
        | Scalar::MemberSet(..)
        | Scalar::Test(..)
        | Scalar::RejectedPattern(..)
        | Scalar::Call(..) => Presence::Absent,
    }
}

/// Stack-inline capacity for flattened conjuncts before spilling to `Vec`.
const INLINE_CONJUNCTS: usize = 16;

/// Stack-inline buffer for flattened conjuncts avoiding temporary heap allocation during compile.
struct FlatConjuncts<'a> {
    /// Fixed-capacity inline slots.
    slots: [LocatedConjunct<'a>; INLINE_CONJUNCTS],
    /// Number of populated slots when `wide` is empty.
    len: Count,
    /// Heap spill buffer for predicates with more than `INLINE_CONJUNCTS` conjuncts.
    wide: Vec<LocatedConjunct<'a>>,
}

/// Append one located conjunct to `buf` without heap allocation up to `INLINE_CONJUNCTS`.
fn push_conjunct<'a>(buf: &mut FlatConjuncts<'a>, item: LocatedConjunct<'a>) {
    if !buf.wide.is_empty() {
        buf.wide.push(item);
        return;
    }
    let idx = usize::from(buf.len);
    if let Some(slot) = buf.slots.get_mut(idx) {
        *slot = item;
        buf.len = Count::from(idx + 1);
    } else {
        buf.wide.reserve(INLINE_CONJUNCTS * 2);
        buf.wide.extend_from_slice(&buf.slots);
        buf.wide.push(item);
        buf.len = Count::from(0_usize);
    }
}

/// Borrow collected conjuncts from `buf` as a contiguous slice.
fn conjunct_slice<'a, 'b>(buf: &'b FlatConjuncts<'a>) -> &'b [LocatedConjunct<'a>] {
    if buf.wide.is_empty() {
        buf.slots.get(..usize::from(buf.len)).unwrap_or(&[])
    } else {
        buf.wide.as_slice()
    }
}

/// Flatten top-level `Scalar::And` conjuncts with bit-encoded `ConjunctPath`s (fails if depth > 64).
fn flatten_with_paths<'a>(
    expr: &'a Scalar,
    path: ConjunctPath,
    out: &mut FlatConjuncts<'a>,
) -> Option<()> {
    if let Scalar::And(left, right) = expr {
        if path.depth >= 64 {
            return None;
        }
        let next_depth = path.depth + 1;
        let left_path = ConjunctPath {
            bits: path.bits,
            depth: next_depth,
        };
        let right_path = ConjunctPath {
            bits: path.bits | (1_u64 << path.depth),
            depth: next_depth,
        };
        flatten_with_paths(left, left_path, out)?;
        flatten_with_paths(right, right_path, out)?;
    } else {
        push_conjunct(out, LocatedConjunct { expr, path });
    }
    Some(())
}

/// Compile a same-kind column-to-column comparison into a lifetime-free `CompiledCheckSpec`.
fn compile_col_col_spec(
    op: Comparator,
    left: &Scalar,
    right: &Scalar,
) -> Option<CompiledCheckSpec> {
    let (Scalar::Column(ls, lc, lk), Scalar::Column(rs, rc, rk)) = (left, right) else {
        return None;
    };
    if lk != rk {
        return None;
    }
    let lhs = ColRef { src: *ls, col: *lc };
    let rhs = ColRef { src: *rs, col: *rc };
    match op {
        Comparator::Equal => Some(CompiledCheckSpec::EqCC(lhs, rhs)),
        Comparator::NotEqual => Some(CompiledCheckSpec::NeCC(lhs, rhs)),
        Comparator::Less
        | Comparator::LessOrEqual
        | Comparator::Greater
        | Comparator::GreaterOrEqual => match lk {
            CellKind::Number => Some(CompiledCheckSpec::SignedCC(op, lhs, rhs)),
            CellKind::Node | CellKind::Span => Some(CompiledCheckSpec::UnsignedCC(op, lhs, rhs)),
            CellKind::Symbol | CellKind::File | CellKind::Flag => None,
        },
    }
}

/// Compile a same-kind column-to-constant comparison into a lifetime-free `CompiledCheckSpec`.
fn compile_col_val_spec(
    op: Comparator,
    left: &Scalar,
    right: &Scalar,
) -> Option<CompiledCheckSpec> {
    for (col_side, val_side, norm_op) in [(left, right, op), (right, left, flip_op(op))] {
        let (Scalar::Column(src, col, ck), Scalar::Value(vk, val)) = (col_side, val_side) else {
            continue;
        };
        if ck != vk || u64::from(*val) == u64::MAX {
            continue;
        }
        let target = ColRef {
            src: *src,
            col: *col,
        };
        let eq_domain = matches!(
            ck,
            CellKind::Symbol | CellKind::Number | CellKind::Node | CellKind::Span | CellKind::Flag
        );
        match norm_op {
            Comparator::Equal if eq_domain => return Some(CompiledCheckSpec::EqCK(target, *val)),
            Comparator::NotEqual if eq_domain => {
                return Some(CompiledCheckSpec::NeCK(target, *val));
            }
            Comparator::Less
            | Comparator::LessOrEqual
            | Comparator::Greater
            | Comparator::GreaterOrEqual => match ck {
                CellKind::Number => {
                    return Some(CompiledCheckSpec::SignedCK(
                        norm_op,
                        target,
                        WholeNumber::from(u64::from(*val).cast_signed()),
                    ));
                }
                CellKind::Node | CellKind::Span => {
                    return Some(CompiledCheckSpec::UnsignedCK(norm_op, target, *val));
                }
                CellKind::Symbol | CellKind::File | CellKind::Flag => {}
            },
            Comparator::Equal | Comparator::NotEqual => {}
        }
    }
    None
}

/// Compile one flattened conjunct into a `CompiledCheckSpec`, returning `None` for constant true.
fn compile_check_spec(pred: &Scalar) -> Option<CompiledCheckSpec> {
    match pred {
        Scalar::Value(kind, word) => {
            if verdict(ScalarCell(*kind, *word)) == PredicateOutcome::Holds {
                None
            } else {
                Some(CompiledCheckSpec::AlwaysFails)
            }
        }
        Scalar::Compare(op, left, right) => Some(
            compile_col_col_spec(*op, left, right)
                .or_else(|| compile_col_val_spec(*op, left, right))
                .unwrap_or(CompiledCheckSpec::Fallback),
        ),
        Scalar::MemberSet(left, vk, _, membership) => {
            if let Scalar::Column(src, col, ck) = left.as_ref()
                && ck == vk
            {
                let target = ColRef {
                    src: *src,
                    col: *col,
                };
                Some(match membership {
                    Membership::Inside => CompiledCheckSpec::InSet(target),
                    Membership::Outside => CompiledCheckSpec::NotInSet(target),
                    Membership::OutsidePresent => CompiledCheckSpec::NotEqSet(target),
                })
            } else {
                Some(CompiledCheckSpec::Fallback)
            }
        }
        Scalar::Column(..)
        | Scalar::And(..)
        | Scalar::Or(..)
        | Scalar::Not(_)
        | Scalar::Member(..)
        | Scalar::Test(..)
        | Scalar::RejectedPattern(..)
        | Scalar::Call(..) => Some(CompiledCheckSpec::Fallback),
    }
}

/// Extract a candidate symbol column referenced by a positive bucket-eligible constraint.
fn candidate_symbol_col(expr: &Scalar, source: SourceOrdinal) -> Option<ColumnNumber> {
    match expr {
        Scalar::Or(left, _) => candidate_symbol_col(left, source),
        Scalar::Compare(Comparator::Equal, lhs, rhs) => {
            for (first, second) in [(lhs.as_ref(), rhs.as_ref()), (rhs.as_ref(), lhs.as_ref())] {
                if let (
                    Scalar::Column(src, col, CellKind::Symbol),
                    Scalar::Value(CellKind::Symbol, _),
                ) = (first, second)
                    && *src == source
                {
                    return Some(*col);
                }
            }
            None
        }
        Scalar::MemberSet(left, CellKind::Symbol, _, Membership::Inside)
        | Scalar::Member(left, _, Membership::Inside) => {
            if let Scalar::Column(src, col, CellKind::Symbol) = left.as_ref()
                && *src == source
            {
                Some(*col)
            } else {
                None
            }
        }
        Scalar::Column(..)
        | Scalar::Value(..)
        | Scalar::Compare(..)
        | Scalar::And(..)
        | Scalar::Not(_)
        | Scalar::Member(..)
        | Scalar::MemberSet(..)
        | Scalar::Test(..)
        | Scalar::RejectedPattern(..)
        | Scalar::Call(..) => None,
    }
}

/// Return the symbol column positively constrained by `conj` on `source` (`select_bucket` match).
fn symbol_bucket_column(conj: &Scalar, source: SourceOrdinal) -> Option<ColumnNumber> {
    let col = candidate_symbol_col(conj, source)?;
    (column_symbol_constraint(conj, source, col) == ColumnWordsMatch::Matched).then_some(col)
}

/// Pick the best single-source indexable candidate among conjuncts matching `side_mask`.
fn best_cached_candidate(
    conjuncts: &[LocatedConjunct<'_>],
    side_mask: SourceMask,
    source: SourceOrdinal,
    exclude_col: Option<ColumnNumber>,
) -> Option<CachedCandidate> {
    let mut best: Option<(CandidateRank, CachedCandidate)> = None;
    let mut side_idx = 0_usize;
    for item in conjuncts {
        if source_mask(item.expr) != Some(side_mask) {
            continue;
        }
        let idx = side_idx;
        side_idx += 1;
        let Some(scored) = single_source_candidate(item.expr, source) else {
            continue;
        };
        let (column, kind, inv_len) = match &scored.candidate {
            Candidates::Literal { column, .. } => {
                (*column, CandidateKind::Literal, Count::from(usize::MAX))
            }
            Candidates::Member { column, keys } => (
                *column,
                CandidateKind::Member,
                Count::from(usize::MAX - keys.len()),
            ),
            Candidates::All | Candidates::Pair { .. } => continue,
        };
        if exclude_col == Some(column) {
            continue;
        }
        let tier = if scored.priority.0 > 0 {
            DomainTier::NonFile
        } else {
            DomainTier::File
        };
        let rank = CandidateRank {
            tier,
            kind,
            priority: scored.priority,
            inv_len,
        };
        if best.as_ref().is_none_or(|(prev, _)| rank > *prev) {
            best = Some((
                rank,
                CachedCandidate {
                    pred_index: Count::from(idx),
                    column,
                    candidate: scored.candidate,
                },
            ));
        }
    }
    best.map(|(_, found)| found)
}

/// Extract a direct same-kind column equality `(0, left) = (1, right)` from one conjunct.
pub(crate) fn cross_equality_spec(conjunct: &Scalar) -> Option<CachedCrossEq> {
    let Scalar::Compare(Comparator::Equal, lhs, rhs) = conjunct else {
        return None;
    };
    for (first, second) in [(lhs.as_ref(), rhs.as_ref()), (rhs.as_ref(), lhs.as_ref())] {
        if let (Scalar::Column(lsrc, left, left_kind), Scalar::Column(rsrc, right, right_kind)) =
            (first, second)
            && usize::from(*lsrc) == 0
            && usize::from(*rsrc) == 1
            && left_kind == right_kind
        {
            return Some(CachedCrossEq {
                left: *left,
                right: *right,
                kind: *left_kind,
            });
        }
    }
    None
}

/// Compile one side's single-source conjuncts matching `required_mask`.
fn compile_tagged_side(
    conjuncts: &[LocatedConjunct<'_>],
    required_mask: SourceMask,
    source: SourceOrdinal,
) -> Box<[TaggedCheckSpec]> {
    let mut out = Vec::new();
    let mut side_idx = 0_usize;
    for item in conjuncts {
        if source_mask(item.expr) != Some(required_mask) {
            continue;
        }
        let idx = side_idx;
        side_idx += 1;
        let Some(spec) = compile_check_spec(item.expr) else {
            continue;
        };
        out.push(TaggedCheckSpec {
            entry: CheckEntry {
                spec,
                path: item.path,
            },
            bucket_col: symbol_bucket_column(item.expr, source),
            pred_index: Count::from(idx),
        });
    }
    out.into_boxed_slice()
}

/// Compile a two-source `CompiledPairPlan` from flattened conjuncts with paths.
fn compile_pair_plan(
    select: &Selection,
    conjuncts: &[LocatedConjunct<'_>],
) -> Option<CompiledPairPlan> {
    let primary_pair = match &select.candidates {
        Candidates::Pair { left, right } => Some((*left, *right)),
        Candidates::All | Candidates::Literal { .. } | Candidates::Member { .. } => None,
    };
    let mut constants = Vec::new();
    let mut non_file_pairs: Vec<CachedCrossEq> = Vec::new();
    let mut file_only_cross = FileOnlyCross::OnlyFile;
    let mut cross_checks = Vec::new();
    for &item in conjuncts {
        match source_mask(item.expr)?.0 {
            0 => {
                if let Some(spec) = compile_check_spec(item.expr) {
                    constants.push(CheckEntry {
                        spec,
                        path: item.path,
                    });
                }
            }
            1 | 2 => {}
            _ => {
                let eq = cross_equality_spec(item.expr);
                if let Some(found) = eq
                    && found.kind != CellKind::File
                {
                    file_only_cross = FileOnlyCross::HasNonFile;
                    if !non_file_pairs
                        .iter()
                        .any(|prior| prior.left == found.left && prior.right == found.right)
                    {
                        non_file_pairs.push(found);
                    }
                }
                let Some(spec) = compile_check_spec(item.expr) else {
                    continue;
                };
                let is_file = eq.is_some_and(|found| found.kind == CellKind::File);
                let is_primary = primary_pair.is_some_and(|(left_col, right_col)| {
                    eq.is_some_and(|found| found.left == left_col && found.right == right_col)
                });
                let kind = match (is_primary, is_file) {
                    (true, true) => CrossCheckKind::PrimaryFileEq,
                    (true, false) => CrossCheckKind::PrimaryEq,
                    (false, true) => CrossCheckKind::FileEq,
                    (false, false) => CrossCheckKind::General,
                };
                cross_checks.push(CrossCheckSpec {
                    entry: CheckEntry {
                        spec,
                        path: item.path,
                    },
                    kind,
                });
            }
        }
    }
    let left_candidate = best_cached_candidate(conjuncts, SourceMask(1), 0.into(), None);
    let left_alt_candidate = left_candidate.as_ref().and_then(|cand| {
        best_cached_candidate(conjuncts, SourceMask(1), 0.into(), Some(cand.column))
    });
    let right_candidate = best_cached_candidate(conjuncts, SourceMask(2), 1.into(), None);
    let right_alt_candidate = right_candidate.as_ref().and_then(|cand| {
        best_cached_candidate(conjuncts, SourceMask(2), 1.into(), Some(cand.column))
    });
    Some(CompiledPairPlan {
        constants: constants.into_boxed_slice(),
        left_checks: compile_tagged_side(conjuncts, SourceMask(1), 0.into()),
        right_checks: compile_tagged_side(conjuncts, SourceMask(2), 1.into()),
        left_candidate,
        left_alt_candidate,
        right_candidate,
        right_alt_candidate,
        non_file_pairs: non_file_pairs.into_boxed_slice(),
        file_only_cross,
        cross_checks: cross_checks.into_boxed_slice(),
    })
}

impl CompiledProjList {
    /// Borrow precompiled projection specs as a contiguous slice.
    #[inline]
    pub(crate) fn as_slice(&self) -> &[CompiledProjSpec] {
        match self {
            Self::Inline { slots, len } => slots.get(..usize::from(*len)).unwrap_or(&[]),
            Self::Wide(slice) => slice.as_ref(),
        }
    }
}

impl SingleCheckList {
    /// Borrow precompiled single-source checks, or `None` when unavailable.
    #[inline]
    pub(crate) fn as_slice(&self) -> Option<&[TaggedCheckSpec]> {
        match self {
            Self::Unavailable => None,
            Self::Empty => Some(&[]),
            Self::One(spec) => Some(std::slice::from_ref(spec)),
            Self::Many(slice) => Some(slice.as_ref()),
        }
    }
}

/// Construct an inactive `CompiledSelectPlan` for non-`Select` step recipes (zero allocation).
pub(crate) fn absent_select_plan() -> CompiledSelectPlan {
    CompiledSelectPlan {
        state: SelectPlanState::Absent,
        input_count: Count::from(0_usize),
        fallibility: Fallibility::Pure,
        has_band_ineq: Presence::Absent,
        used_cols: [ALL_COLUMNS_MASK; 2],
        has_bucket_filter: [Presence::Absent; 2],
        proj_specs: CompiledProjList::Inline {
            slots: std::array::from_fn(|_| CompiledProjSpec::Value(CellWord::from(0_u64))),
            len: Count::from(0_usize),
        },
        dedup_clean: Box::default(),
        dedup_general: Box::default(),
        pair: None,
        single_checks: SingleCheckList::Unavailable,
    }
}

/// Compile one projection expression into a lifetime-free `CompiledProjSpec`.
fn compile_one_proj(idx: Count, expr: &Scalar) -> CompiledProjSpec {
    match expr {
        Scalar::Column(src, col, _) => CompiledProjSpec::Column {
            src: *src,
            col: *col,
        },
        Scalar::Value(_, word) => CompiledProjSpec::Value(*word),
        Scalar::Compare(..)
        | Scalar::And(..)
        | Scalar::Or(..)
        | Scalar::Not(_)
        | Scalar::Member(..)
        | Scalar::MemberSet(..)
        | Scalar::Test(..)
        | Scalar::RejectedPattern(..)
        | Scalar::Call(..) => CompiledProjSpec::Fallback(idx),
    }
}

/// Compile projection expressions into inline-or-boxed `CompiledProjList` descriptors.
fn compile_proj_specs(values: &[Scalar]) -> CompiledProjList {
    if values.len() <= INLINE_PROJ_SPECS {
        let mut slots = std::array::from_fn(|_| CompiledProjSpec::Value(CellWord::from(0_u64)));
        for (idx, (slot, expr)) in slots.iter_mut().zip(values.iter()).enumerate() {
            *slot = compile_one_proj(Count::from(idx), expr);
        }
        return CompiledProjList::Inline {
            slots,
            len: Count::from(values.len()),
        };
    }
    CompiledProjList::Wide(
        values
            .iter()
            .enumerate()
            .map(|(idx, expr)| compile_one_proj(Count::from(idx), expr))
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    )
}

/// Compile single-source checks into `SingleCheckList`, keeping 0..=1 checks allocation-free.
fn compile_single_checks(conjuncts: &[LocatedConjunct<'_>]) -> SingleCheckList {
    let mut first: Option<TaggedCheckSpec> = None;
    let mut many: Option<Vec<TaggedCheckSpec>> = None;
    for (idx, item) in conjuncts.iter().enumerate() {
        let Some(spec) = compile_check_spec(item.expr) else {
            continue;
        };
        let tagged = TaggedCheckSpec {
            entry: CheckEntry {
                spec,
                path: item.path,
            },
            bucket_col: symbol_bucket_column(item.expr, 0.into()),
            pred_index: Count::from(idx),
        };
        if let Some(vec) = &mut many {
            vec.push(tagged);
        } else if let Some(prev) = first.take() {
            many = Some(vec![prev, tagged]);
        } else {
            first = Some(tagged);
        }
    }
    if let Some(vec) = many {
        SingleCheckList::Many(vec.into_boxed_slice())
    } else if let Some(only) = first {
        SingleCheckList::One(only)
    } else {
        SingleCheckList::Empty
    }
}

/// Collect active output column ordinals for deduplication, eliding `CellKind::File` when requested.
fn collect_dedup_cols(values: &[Scalar], elision: FileElision) -> Box<[ColumnNumber]> {
    if values.is_empty() {
        return Box::default();
    }
    let mut cols = Vec::with_capacity(values.len());
    for (idx, expr) in values.iter().enumerate() {
        let Ok(col_u32) = u32::try_from(idx) else {
            continue;
        };
        if elision == FileElision::ElideFile && matches!(expr, Scalar::Column(_, _, CellKind::File))
        {
            continue;
        }
        cols.push(ColumnNumber::from(col_u32));
    }
    if cols.is_empty() {
        cols.push(ColumnNumber::from(0_u32));
    }
    cols.into_boxed_slice()
}

/// Compile one static `CompiledSelectPlan` from a `Selection` and input count.
pub(crate) fn compile_select_plan(select: &Selection, input_count: Count) -> CompiledSelectPlan {
    use crate::operator_catalog::collections::operators::select::types::Multiplicity;
    let condition = &select.condition;
    let fallibility = has_fallible(condition);
    let has_band_ineq = has_band_inequality(condition);
    let used_cols = [
        used_column_mask(condition, &select.values, 0.into()),
        used_column_mask(condition, &select.values, 1.into()),
    ];
    let mut flat_buf = FlatConjuncts {
        slots: [LocatedConjunct {
            expr: condition,
            path: ConjunctPath { bits: 0, depth: 0 },
        }; INLINE_CONJUNCTS],
        len: Count::from(0_usize),
        wide: Vec::new(),
    };
    let paths_ok =
        flatten_with_paths(condition, ConjunctPath { bits: 0, depth: 0 }, &mut flat_buf).is_some();
    let flat_slice = conjunct_slice(&flat_buf);
    let bucket_presence = |source: SourceOrdinal| {
        let hit = if paths_ok {
            flat_slice
                .iter()
                .any(|item| single_source_candidate(item.expr, source).is_some())
        } else {
            let mut raw = Vec::new();
            crate::operator_catalog::concepts::select_execution::service::flatten_conjuncts(
                condition, &mut raw,
            );
            raw.iter()
                .any(|conj| single_source_candidate(conj, source).is_some())
        };
        if hit {
            Presence::Present
        } else {
            Presence::Absent
        }
    };
    let has_bucket_filter = [bucket_presence(0.into()), bucket_presence(1.into())];
    let count = usize::from(input_count);
    let pair = (count == 2 && paths_ok && fallibility == Fallibility::Pure)
        .then(|| compile_pair_plan(select, flat_slice).map(Box::new))
        .flatten();
    let single_checks = if count == 1 && paths_ok {
        compile_single_checks(flat_slice)
    } else {
        SingleCheckList::Unavailable
    };
    let proj_specs = compile_proj_specs(&select.values);
    let (dedup_clean, dedup_general) = if select.multiplicity == Multiplicity::Distinct {
        (
            collect_dedup_cols(&select.values, FileElision::ElideFile),
            collect_dedup_cols(&select.values, FileElision::KeepFile),
        )
    } else {
        (Box::default(), Box::default())
    };
    CompiledSelectPlan {
        state: SelectPlanState::Ready,
        input_count,
        fallibility,
        has_band_ineq,
        used_cols,
        has_bucket_filter,
        proj_specs,
        dedup_clean,
        dedup_general,
        pair,
        single_checks,
    }
}

/// Borrow the precompiled `CompiledSelectPlan` owned by `step` when active and matching `input_count`.
pub(crate) fn get_or_compile_select_plan(
    step: &StepRecipe,
    input_count: Count,
) -> Option<&CompiledSelectPlan> {
    let plan = &step.select_plan;
    (plan.state == SelectPlanState::Ready && plan.input_count == input_count).then_some(plan)
}

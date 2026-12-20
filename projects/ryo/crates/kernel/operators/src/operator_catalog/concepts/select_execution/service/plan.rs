//! Static compilation of `SelectPlan` specs from a prepared `Selection`.
use super::super::schema::{
    CandidateKind, CandidateScore, ColumnPredicate, CompiledSide, ConjunctSummary, Conjuncts,
    DomainTier, FileElision, FlatConjuncts, INLINE_CONJUNCTS, LocatedConjunct, ScoredCandidate,
    SourceMask, SourcePredicate,
};
use crate::compare::schema::ScalarCell;
use crate::compare::types::{
    Comparator, LiteralWord, Membership, PredicateOutcome, Scalar, WholeNumber,
};
use crate::operator_catalog::collections::operators::select::types::{
    BucketConstraint, CachedCandidate, Candidates, CheckEntry, ColRef, CompiledCheckSpec,
    CompiledDedupCols, CompiledPairPlan, CompiledProjList, CompiledProjSpec, ConjunctPath,
    CrossCheckKind, CrossCheckSpec, CrossEqualityKey, Fallibility, FileOnlyCross,
    INLINE_PROJ_SPECS, Multiplicity, PathBits, PathDepth, SelectPlan, SingleCheckList,
    SourceBucketHint, TaggedCheckSpec,
};
use crate::run::types::ColumnMask;
use crate::steps::types::SourceOrdinal;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, Count};
use ryo_tree::tree_read::types::Presence;

/// Append one located conjunct to `buf`, spilling to `wide` only beyond `INLINE_CONJUNCTS`.
fn push_conjunct<'a>(buf: &mut FlatConjuncts<'a>, item: LocatedConjunct<'a>) {
    if !buf.wide.is_empty() {
        buf.wide.push(item);
        return;
    }
    let used = usize::from(buf.len);
    if let Some(slot) = buf.slots.get_mut(used) {
        *slot = item;
        buf.len = Count::from(used + 1_usize);
        return;
    }
    buf.wide.reserve(INLINE_CONJUNCTS * 2_usize);
    buf.wide.extend_from_slice(&buf.slots);
    buf.wide.push(item);
}

/// Borrow accumulated conjuncts from `buf` as a contiguous slice.
fn conjunct_slice<'a>(buf: &'a FlatConjuncts<'a>) -> &'a [LocatedConjunct<'a>] {
    if buf.wide.is_empty() {
        buf.slots.get(..usize::from(buf.len)).unwrap_or(&[])
    } else {
        buf.wide.as_slice()
    }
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
fn has_band_inequality(expr: &Scalar) -> Presence {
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

/// Flatten `Scalar::And` leaves left-to-right while encoding root-to-leaf paths in `ConjunctPath`.
fn flatten_with_paths<'a>(
    expr: &'a Scalar,
    path: ConjunctPath,
    out: &mut FlatConjuncts<'a>,
) -> Option<()> {
    match expr {
        Scalar::And(left, right) => {
            if u32::from(path.depth.0) >= u64::BITS {
                return None;
            }
            let next_depth = PathDepth(path.depth.0 + 1_u8);
            let bit = 1_u64 << u32::from(path.depth.0);
            flatten_with_paths(
                left,
                ConjunctPath {
                    bits: path.bits,
                    depth: next_depth,
                },
                out,
            )?;
            flatten_with_paths(
                right,
                ConjunctPath {
                    bits: PathBits(path.bits.0 | bit),
                    depth: next_depth,
                },
                out,
            )
        }
        Scalar::Column(..)
        | Scalar::Value(..)
        | Scalar::Compare(..)
        | Scalar::Or(..)
        | Scalar::Not(_)
        | Scalar::Member(..)
        | Scalar::MemberSet(..)
        | Scalar::Test(..)
        | Scalar::RejectedPattern(..)
        | Scalar::Call(..) => {
            push_conjunct(out, LocatedConjunct { expr, path });
            Some(())
        }
    }
}

/// Extract the unique `Symbol` column positively constrained by `expr` on `source`, if any.
fn symbol_bucket_column(expr: &Scalar, source: SourceOrdinal) -> Option<ColumnNumber> {
    match expr {
        Scalar::Or(left, right) => {
            let left_col = symbol_bucket_column(left, source)?;
            let right_col = symbol_bucket_column(right, source)?;
            (left_col == right_col).then_some(left_col)
        }
        Scalar::Compare(Comparator::Equal, lhs, rhs) => {
            for (first, second) in [(lhs.as_ref(), rhs.as_ref()), (rhs.as_ref(), lhs.as_ref())] {
                if let (
                    Scalar::Column(src, col, CellKind::Symbol),
                    Scalar::Value(CellKind::Symbol, key),
                ) = (first, second)
                    && *src == source
                    && u64::from(*key) != u64::MAX
                {
                    return Some(*col);
                }
            }
            None
        }
        Scalar::MemberSet(left, CellKind::Symbol, _, Membership::Inside) => {
            if let Scalar::Column(src, col, CellKind::Symbol) = left.as_ref()
                && *src == source
            {
                return Some(*col);
            }
            None
        }
        Scalar::Member(left, items, Membership::Inside) => {
            if let Scalar::Column(src, col, CellKind::Symbol) = left.as_ref()
                && *src == source
                && items
                    .iter()
                    .all(|item| matches!(item, Scalar::Value(CellKind::Symbol, _)))
            {
                return Some(*col);
            }
            None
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

/// Compile a same-kind column-to-column comparison into a `CompiledCheckSpec`.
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
    let lref = ColRef { src: *ls, col: *lc };
    let rref = ColRef { src: *rs, col: *rc };
    match op {
        Comparator::Equal => Some(CompiledCheckSpec::EqCC(lref, rref)),
        Comparator::NotEqual => Some(CompiledCheckSpec::NeCC(lref, rref)),
        Comparator::Less
        | Comparator::LessOrEqual
        | Comparator::Greater
        | Comparator::GreaterOrEqual => match lk {
            CellKind::Number => Some(CompiledCheckSpec::SignedCC(op, lref, rref)),
            CellKind::Node | CellKind::Span => Some(CompiledCheckSpec::UnsignedCC(op, lref, rref)),
            CellKind::Symbol | CellKind::File | CellKind::Flag => None,
        },
    }
}

/// Compile a same-kind column-to-constant comparison into a `CompiledCheckSpec`.
fn compile_col_val_spec(
    op: Comparator,
    left: &Scalar,
    right: &Scalar,
) -> Option<CompiledCheckSpec> {
    for (col_side, val_side, norm_op) in [(left, right, op), (right, left, flip_op(op))] {
        let (Scalar::Column(src, col, ck), Scalar::Value(vk, val)) = (col_side, val_side) else {
            continue;
        };
        if ck != vk {
            continue;
        }
        if u64::from(*val) == u64::MAX {
            if *ck != CellKind::File {
                return Some(CompiledCheckSpec::AlwaysFails);
            }
            continue;
        }
        let target = ColRef {
            src: *src,
            col: *col,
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
                return Some(CompiledCheckSpec::EqCK(target, *val));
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
fn compile_check_spec(expr: &Scalar) -> Option<CompiledCheckSpec> {
    match expr {
        Scalar::Value(kind, word) => {
            if PredicateOutcome::from(ScalarCell(*kind, *word)) == PredicateOutcome::Holds {
                None
            } else {
                Some(CompiledCheckSpec::AlwaysFails)
            }
        }
        Scalar::Column(src, col, CellKind::Flag) => Some(CompiledCheckSpec::FlagCol(ColRef {
            src: *src,
            col: *col,
        })),
        Scalar::Column(..) => Some(CompiledCheckSpec::ScalarText),
        Scalar::Compare(op, left, right) => Some(
            compile_col_col_spec(*op, left, right)
                .or_else(|| compile_col_val_spec(*op, left, right))
                .unwrap_or(CompiledCheckSpec::ScalarText),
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
                Some(CompiledCheckSpec::ScalarText)
            }
        }
        Scalar::And(..) | Scalar::Or(..) | Scalar::Not(_) | Scalar::Member(..) => {
            Some(CompiledCheckSpec::ExprTree)
        }
        Scalar::Test(..) | Scalar::RejectedPattern(..) | Scalar::Call(..) => {
            Some(CompiledCheckSpec::ScalarText)
        }
    }
}

/// Compile one output projection expression at ordinal `idx`.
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

/// Compile output projection expressions into an inline-first `CompiledProjList`.
fn compile_proj_specs(values: &[Scalar]) -> CompiledProjList {
    if values.len() <= INLINE_PROJ_SPECS {
        let mut slots = [CompiledProjSpec::Value(CellWord::from(u64::MAX)); INLINE_PROJ_SPECS];
        for (idx, (slot, expr)) in slots.iter_mut().zip(values.iter()).enumerate() {
            *slot = compile_one_proj(Count::from(idx), expr);
        }
        return CompiledProjList::Inline {
            slots,
            len: Count::from(values.len()),
        };
    }
    let wide = values
        .iter()
        .enumerate()
        .map(|(idx, expr)| compile_one_proj(Count::from(idx), expr))
        .collect::<Vec<_>>()
        .into_boxed_slice();
    CompiledProjList::Wide(wide)
}

/// Compile single-source checks when every conjunct references at most source 0.
fn compile_single_checks(conjuncts: &[LocatedConjunct<'_>]) -> SingleCheckList {
    let mut first: Option<TaggedCheckSpec> = None;
    let mut many: Option<Vec<TaggedCheckSpec>> = None;
    for (idx, item) in conjuncts.iter().enumerate() {
        let Some(mask) = Option::<SourceMask>::from(item.expr) else {
            return SingleCheckList::Unavailable;
        };
        if (mask.0 & !1_u64) != 0_u64 {
            return SingleCheckList::Unavailable;
        }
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

/// Score a single-source candidate conjunct, optionally excluding `exclude_col`.
fn pick_best_side_candidate(
    items: &[LocatedConjunct<'_>],
    source: SourceOrdinal,
    exclude_col: Option<ColumnNumber>,
) -> Option<CachedCandidate> {
    let mut best: Option<(CandidateScore, CachedCandidate)> = None;
    for (idx, item) in items.iter().enumerate() {
        let Some(scored) = Option::<ScoredCandidate>::from(SourcePredicate(item.expr, source))
        else {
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
        let tier = if scored.priority.0 > 0_u8 {
            DomainTier::NonFile
        } else {
            DomainTier::File
        };
        let score = CandidateScore {
            tier,
            kind,
            priority: scored.priority,
            inv_len,
        };
        if best.as_ref().is_none_or(|(prev, _)| score > *prev) {
            best = Some((
                score,
                CachedCandidate {
                    pred_index: Count::from(idx),
                    column,
                    candidate: scored.candidate,
                },
            ));
        }
    }
    best.map(|(_, candidate)| candidate)
}

/// Compile one side's tagged checks and primary/alternate cached candidates.
fn compile_side(items: &[LocatedConjunct<'_>], source: SourceOrdinal) -> CompiledSide {
    let mut checks = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let Some(spec) = compile_check_spec(item.expr) else {
            continue;
        };
        checks.push(TaggedCheckSpec {
            entry: CheckEntry {
                spec,
                path: item.path,
            },
            bucket_col: symbol_bucket_column(item.expr, source),
            pred_index: Count::from(idx),
        });
    }
    let primary = pick_best_side_candidate(items, source, None);
    let alt = primary
        .as_ref()
        .and_then(|best| pick_best_side_candidate(items, source, Some(best.column)));
    CompiledSide {
        checks: checks.into_boxed_slice(),
        primary,
        alt,
    }
}

/// Extract a direct same-kind column equality `(0, left) = (1, right)` from one conjunct.
fn cross_equality(expr: &Scalar) -> Option<CrossEqualityKey> {
    let Scalar::Compare(Comparator::Equal, lhs, rhs) = expr else {
        return None;
    };
    for (first, second) in [(lhs.as_ref(), rhs.as_ref()), (rhs.as_ref(), lhs.as_ref())] {
        if let (Scalar::Column(lsrc, left, left_kind), Scalar::Column(rsrc, right, right_kind)) =
            (first, second)
            && usize::from(*lsrc) == 0_usize
            && usize::from(*rsrc) == 1_usize
            && left_kind == right_kind
        {
            return Some(CrossEqualityKey {
                left: *left,
                right: *right,
                kind: *left_kind,
            });
        }
    }
    None
}

/// Compile a static two-source pushdown/equijoin plan from flattened located conjuncts.
fn compile_pair_plan(
    conjuncts: &[LocatedConjunct<'_>],
    candidates: &Candidates,
) -> Option<CompiledPairPlan> {
    let mut constants = Vec::new();
    let mut left_items = Vec::new();
    let mut right_items = Vec::new();
    let mut cross_items = Vec::new();

    for &item in conjuncts {
        let mask = Option::<SourceMask>::from(item.expr)?;
        match mask.0 {
            0_u64 => {
                if let Some(spec) = compile_check_spec(item.expr) {
                    constants.push(CheckEntry {
                        spec,
                        path: item.path,
                    });
                }
            }
            1_u64 => left_items.push(item),
            2_u64 => right_items.push(item),
            _ => cross_items.push(item),
        }
    }
    let left_side = compile_side(&left_items, 0.into());
    let right_side = compile_side(&right_items, 1.into());
    let primary_pair = match candidates {
        Candidates::Pair { left, right } => Some((*left, *right)),
        Candidates::All | Candidates::Literal { .. } | Candidates::Member { .. } => None,
    };
    let mut non_file_pairs: Vec<CrossEqualityKey> = Vec::new();
    let mut file_only_cross = FileOnlyCross::OnlyFile;
    let mut cross_checks = Vec::with_capacity(cross_items.len());
    for item in cross_items {
        let eq = cross_equality(item.expr);
        if let Some(key) = eq
            && key.kind != CellKind::File
        {
            file_only_cross = FileOnlyCross::HasNonFile;
            if !non_file_pairs
                .iter()
                .any(|prior| prior.left == key.left && prior.right == key.right)
            {
                non_file_pairs.push(key);
            }
        }
        let Some(spec) = compile_check_spec(item.expr) else {
            continue;
        };
        let kind = match eq {
            Some(key) => {
                let is_primary = primary_pair == Some((key.left, key.right));
                let is_file = key.kind == CellKind::File;
                match (is_primary, is_file) {
                    (true, true) => CrossCheckKind::PrimaryFileEq,
                    (true, false) => CrossCheckKind::PrimaryEq,
                    (false, true) => CrossCheckKind::FileEq,
                    (false, false) => CrossCheckKind::General,
                }
            }
            None => CrossCheckKind::General,
        };
        cross_checks.push(CrossCheckSpec {
            entry: CheckEntry {
                spec,
                path: item.path,
            },
            kind,
        });
    }
    Some(CompiledPairPlan {
        constants: constants.into_boxed_slice(),
        left_checks: left_side.checks,
        right_checks: right_side.checks,
        left_candidate: left_side.primary,
        left_alt_candidate: left_side.alt,
        right_candidate: right_side.primary,
        right_alt_candidate: right_side.alt,
        non_file_pairs: non_file_pairs.into_boxed_slice(),
        file_only_cross,
        cross_checks: cross_checks.into_boxed_slice(),
    })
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

/// Record every referenced column of source 0 and source 1 into `used`.
fn mark_used_columns(term: &Scalar, used: &mut [ColumnMask; 2]) {
    match term {
        Scalar::Column(source, col, _) => {
            if let Some(mask) = used.get_mut(usize::from(*source)) {
                let idx = u32::from(*col);
                if idx < u64::BITS {
                    mask.0 |= 1_u64 << idx;
                } else {
                    mask.0 = u64::MAX;
                }
            }
        }
        Scalar::Value(..) => {}
        Scalar::Compare(_, left, right) | Scalar::And(left, right) | Scalar::Or(left, right) => {
            mark_used_columns(left, used);
            mark_used_columns(right, used);
        }
        Scalar::Not(inner) | Scalar::MemberSet(inner, ..) | Scalar::Test(_, inner, _) => {
            mark_used_columns(inner, used);
        }
        Scalar::Member(subject, items, _) => {
            mark_used_columns(subject, used);
            for item in items {
                mark_used_columns(item, used);
            }
        }
        Scalar::RejectedPattern(_, _, args) | Scalar::Call(_, args) => {
            for arg in args {
                mark_used_columns(arg, used);
            }
        }
    }
}

/// Collect bucket constraints, cross equalities, and per-source bucket hints from flattened conjuncts.
fn summarize_conjuncts(
    condition: &Scalar,
    conjuncts: &[&Scalar],
    fallibility: Fallibility,
) -> ConjunctSummary {
    let mut source_bucket_hints = [SourceBucketHint::Absent; 2];
    let mut cross_equalities = Vec::new();
    let mut seen_cols: Vec<(SourceOrdinal, ColumnNumber)> = Vec::new();
    for &conjunct in conjuncts {
        for (idx, hint) in source_bucket_hints.iter_mut().enumerate() {
            if *hint == SourceBucketHint::Absent
                && Option::<ScoredCandidate>::from(SourcePredicate(conjunct, idx.into())).is_some()
            {
                *hint = SourceBucketHint::Present;
            }
        }
        if let Some(eq) = cross_equality(conjunct) {
            cross_equalities.push(eq);
        } else if let Scalar::Compare(Comparator::Equal, left, right) = conjunct {
            match (left.as_ref(), right.as_ref()) {
                (Scalar::Column(src, col, _), Scalar::Value(..))
                | (Scalar::Value(..), Scalar::Column(src, col, _)) => {
                    let key = (*src, *col);
                    if !seen_cols.contains(&key) {
                        seen_cols.push(key);
                    }
                }
                _ => {}
            }
        } else if let Scalar::Member(subject, _, Membership::Inside)
        | Scalar::MemberSet(subject, _, _, Membership::Inside) = conjunct
            && let Scalar::Column(src, col, _) = subject.as_ref()
        {
            let key = (*src, *col);
            if !seen_cols.contains(&key) {
                seen_cols.push(key);
            }
        } else {
            // Other conjuncts do not introduce positive literal constraints.
        }
    }
    let mut bucket_constraints = Vec::new();
    if fallibility != Fallibility::Fallible {
        for (source, column) in seen_cols {
            if let Some(words) =
                Option::<Vec<LiteralWord>>::from(ColumnPredicate(condition, source, column))
            {
                bucket_constraints.push(BucketConstraint {
                    source,
                    column,
                    words: words.into_boxed_slice(),
                });
            }
        }
    }
    ConjunctSummary {
        bucket_constraints: bucket_constraints.into_boxed_slice(),
        cross_equalities: cross_equalities.into_boxed_slice(),
        source_bucket_hints,
    }
}

/// Compile one static `SelectPlan` from a selection's condition, projections, candidates, and multiplicity.
pub(super) fn compile_select_plan(
    condition: &Scalar,
    values: &[Scalar],
    candidates: &Candidates,
    multiplicity: Multiplicity,
) -> SelectPlan {
    let fallibility = Fallibility::from(condition);
    let has_band_ineq = has_band_inequality(condition);
    let mut used_columns = [ColumnMask::EMPTY; 2];
    mark_used_columns(condition, &mut used_columns);
    for expr in values {
        mark_used_columns(expr, &mut used_columns);
    }
    let root_path = ConjunctPath {
        bits: PathBits(0_u64),
        depth: PathDepth(0_u8),
    };
    let mut flat_buf = FlatConjuncts {
        slots: [LocatedConjunct {
            expr: condition,
            path: root_path,
        }; INLINE_CONJUNCTS],
        len: Count::from(0_usize),
        wide: Vec::new(),
    };
    let paths_ok = flatten_with_paths(condition, root_path, &mut flat_buf).is_some();
    let flat_slice = conjunct_slice(&flat_buf);
    let raw_storage: Vec<&Scalar>;
    let raw_slice: &[&Scalar] = if paths_ok {
        raw_storage = flat_slice.iter().map(|item| item.expr).collect();
        raw_storage.as_slice()
    } else {
        raw_storage = Conjuncts::from(condition).0;
        raw_storage.as_slice()
    };
    let summary = summarize_conjuncts(condition, raw_slice, fallibility);
    let single_checks = if paths_ok {
        compile_single_checks(flat_slice)
    } else {
        SingleCheckList::Unavailable
    };
    let pair = (paths_ok && fallibility == Fallibility::Pure)
        .then(|| compile_pair_plan(flat_slice, candidates).map(Box::new))
        .flatten();
    let proj_specs = compile_proj_specs(values);
    let (dedup_clean, dedup_general) = if multiplicity == Multiplicity::Distinct {
        (
            collect_dedup_cols(values, FileElision::ElideFile),
            collect_dedup_cols(values, FileElision::KeepFile),
        )
    } else {
        (Box::default(), Box::default())
    };
    SelectPlan {
        fallibility,
        has_band_ineq,
        used_columns,
        bucket_constraints: summary.bucket_constraints,
        cross_equalities: summary.cross_equalities,
        source_bucket_hints: summary.source_bucket_hints,
        proj_specs: Some(proj_specs),
        dedup_cols: Some(CompiledDedupCols {
            clean: dedup_clean,
            general: dedup_general,
        }),
        single_checks,
        pair,
    }
}

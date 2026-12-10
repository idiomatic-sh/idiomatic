// ignore: idiomatic.arch/file-length - sorted-band join and two-source pushdown equijoin share band classification, filtered-row collection, and pair driving as one cohesive module
//! Sorted-band join/semi-join and two-source filter pushdown execution without collaborator params.
use super::schema::{BandBound, BandDomain, BandEq, BandHandled, BandShape, BandSide, SplitPair};
use crate::compare::collections::functions::interface::FunctionOperation;
use crate::compare::schema::ScalarCell;
use crate::compare::service::{scalar_function, verdict};
use crate::compare::types::{Comparator, PredicateOutcome, Scalar};
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::concepts::arguments::types::ProbeMark;
use crate::operator_catalog::concepts::columns::service::row_numbers;
use crate::operator_catalog::concepts::select_execution::service::{
    Fallibility, PairDirection, SourceMask, flatten_conjuncts, has_fallible,
    single_source_candidate, source_mask,
};
use crate::operator_catalog::errors::OperatorFault;
use rustc_hash::FxHashMap;
use ryo_table::{CellKind, CellWord, ColumnNumber, ColumnRead as _, Count, RowNumber, TableRead};
use std::hash::Hasher as _;

/// Hashed equality partition key for one sorted-band row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct BandKey(u64);

/// Order-preserving signed 64-bit sort key for a band inequality column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct BandOrder(i64);

/// One entry in the sorted probed-side band layout.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct BandEntry {
    /// Equality partition key hash.
    key: BandKey,
    /// Order-preserving band column value.
    order: BandOrder,
    /// Row number in the probed source.
    row: RowNumber,
}

/// Contiguous slice range inside [`BandIndex::layout`] for one [`BandKey`].
#[derive(Clone, Copy)]
struct RunRange {
    /// Inclusive start index.
    start: Count,
    /// Exclusive end index.
    end: Count,
}

/// Matched `(left, right)` row pair buffered for encounter-order sorting when driven in reverse.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct MatchedPair {
    /// Left source row number.
    left: RowNumber,
    /// Right source row number.
    right: RowNumber,
}

/// Whether a semi-join stops after the first matching probed row or emits all matches.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ProbeStop {
    /// Emit all matching partner rows.
    Exhaustive,
    /// Stop after the first matching partner row.
    StopOnFirst,
}

/// Whether projected expressions reference the probed side.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ProbedAccess {
    /// Projections depend only on the kept side.
    KeptOnly,
    /// At least one projection reads from the probed side.
    ReadsProbed,
}

/// Whether all inequality bounds share `band_kind` or require per-candidate mixed-kind rechecks.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BoundKindMatch {
    /// Every bound evaluated to `band_kind`.
    Uniform,
    /// At least one bound evaluated to a different cell kind.
    Mixed,
}

/// Whether a conjunct was absorbed into band equalities/bounds or remained residual.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BandPlacement {
    /// Conjunct was placed into `eqs` or `band`.
    Placed,
    /// Conjunct belongs in `rest`.
    Residual,
}

/// Outcome of checking a slice of predicate conjuncts against a row tuple.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ConjunctVerdict {
    /// Every conjunct held.
    Holds,
    /// At least one conjunct failed.
    Fails,
}

/// Whether driver rows still need single-source filter evaluation during equijoin iteration.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DriverFilter {
    /// Evaluate `driver_preds` per driver row.
    CheckDriver,
    /// Driver rows were already filtered by an indexed single-source pass.
    AlreadyFiltered,
}

/// Whether matched pairs can be emitted immediately or must be sorted into `(lhs, rhs)` order.
#[derive(Clone, Copy, PartialEq, Eq)]
enum OutputOrder {
    /// Emit matched pairs immediately in driver order.
    Direct,
    /// Buffer and sort matched pairs by `(left, right)` before emission.
    ReorderByLeft,
}

/// Chosen sorted-band decomposition paired with its semi-join stop policy.
struct BandPlan<'a> {
    /// Classified band shape.
    shape: BandShape<'a>,
    /// Semi-join stop policy.
    stop: ProbeStop,
}

/// Active band column accumulator while scanning conjuncts.
struct BandSlot<'a> {
    /// Inequality band column on the probed side.
    column: ColumnNumber,
    /// Cell kind of `column`.
    kind: CellKind,
    /// Signed or unsigned sort domain.
    domain: BandDomain,
    /// Accumulated bounds on `column`.
    bounds: Vec<BandBound<'a>>,
}

/// Equality join columns for a two-source equijoin.
#[derive(Clone, Copy)]
struct EquijoinKeys {
    /// Join column in the left source.
    left: ColumnNumber,
    /// Join column in the right source.
    right: ColumnNumber,
}

/// Pair of opened two-source table readers.
#[derive(Clone, Copy)]
struct PairSources<'a, S> {
    /// Left source (`BandSide::Left`).
    lhs: &'a S,
    /// Right source (`BandSide::Right`).
    rhs: &'a S,
}

/// Opposite side of a two-source select.
const fn side_opposite(side: BandSide) -> BandSide {
    match side {
        BandSide::Left => BandSide::Right,
        BandSide::Right => BandSide::Left,
    }
}

/// Source ordinal corresponding to `side`.
fn side_ordinal(side: BandSide) -> crate::operator_catalog::concepts::tokens::types::SourceOrdinal {
    match side {
        BandSide::Left => 0.into(),
        BandSide::Right => 1.into(),
    }
}

/// Single-bit [`SourceMask`] for `side`.
const fn side_mask(side: BandSide) -> SourceMask {
    match side {
        BandSide::Left => SourceMask(1),
        BandSide::Right => SourceMask(2),
    }
}

/// Write a row ordinal into `side` of a two-source row pair without panicking.
fn set_side(pair: &mut [RowNumber; 2], side: BandSide, row: RowNumber) {
    match side {
        BandSide::Left => pair[0] = row,
        BandSide::Right => pair[1] = row,
    }
}

/// Reverse the direction of an ordering comparator when swapping its operands.
const fn flip_comparator(op: Comparator) -> Comparator {
    match op {
        Comparator::Less => Comparator::Greater,
        Comparator::LessOrEqual => Comparator::GreaterOrEqual,
        Comparator::Greater => Comparator::Less,
        Comparator::GreaterOrEqual => Comparator::LessOrEqual,
        Comparator::Equal => Comparator::Equal,
        Comparator::NotEqual => Comparator::NotEqual,
    }
}

/// Static cell kind guaranteed for `expr`, when known without inspecting row data.
fn scalar_kind(expr: &Scalar) -> Option<CellKind> {
    match expr {
        Scalar::Column(_, _, kind) | Scalar::Value(kind, _) => Some(*kind),
        Scalar::Compare(..)
        | Scalar::And(..)
        | Scalar::Or(..)
        | Scalar::Not(_)
        | Scalar::Member(..)
        | Scalar::MemberSet(..)
        | Scalar::Test(..) => Some(CellKind::Flag),
        Scalar::Call(function, _) => match scalar_function(*function).operation {
            FunctionOperation::MakeText(_) => Some(CellKind::Symbol),
            FunctionOperation::Predicate(_) => Some(CellKind::Flag),
        },
        Scalar::RejectedPattern(..) => None,
    }
}

/// Map a cell word in `domain` into an order-preserving signed 64-bit sort key.
fn to_band_ord(domain: BandDomain, word: CellWord) -> BandOrder {
    let raw = u64::from(word);
    BandOrder(match domain {
        BandDomain::Signed => raw.cast_signed(),
        BandDomain::Unsigned => (raw ^ (1_u64 << 63)).cast_signed(),
    })
}

/// Check whether any projection expression references `side`.
fn values_use_source(values: &[Scalar], side: BandSide) -> ProbedAccess {
    let bit = side_mask(side).0;
    let reads = values
        .iter()
        .any(|expr| source_mask(expr).is_none_or(|mask| (mask.0 & bit) != 0));
    if reads {
        ProbedAccess::ReadsProbed
    } else {
        ProbedAccess::KeptOnly
    }
}

/// Partition flattened two-source conjuncts into constant, left-only, right-only, and cross-source groups.
pub(crate) fn split_pair(condition: &Scalar) -> Option<SplitPair<'_>> {
    let mut conjuncts = Vec::new();
    flatten_conjuncts(condition, &mut conjuncts);
    let mut split = SplitPair {
        constants: Vec::new(),
        left: Vec::new(),
        right: Vec::new(),
        cross: Vec::new(),
    };
    for conjunct in conjuncts {
        match source_mask(conjunct)?.0 {
            0 => split.constants.push(conjunct),
            1 => split.left.push(conjunct),
            2 => split.right.push(conjunct),
            _ => split.cross.push(conjunct),
        }
    }
    Some(split)
}

/// Try to classify one cross-source comparison conjunct as a band equality or inequality bound.
fn place_band_compare<'a>(
    conjunct: &'a Scalar,
    probed_side: BandSide,
    kept_mask: SourceMask,
    eqs: &mut Vec<BandEq<'a>>,
    band: &mut Option<BandSlot<'a>>,
) -> BandPlacement {
    let Scalar::Compare(op, left, right) = conjunct else {
        return BandPlacement::Residual;
    };
    let sides = [
        (left.as_ref(), right.as_ref(), *op),
        (right.as_ref(), left.as_ref(), flip_comparator(*op)),
    ];
    for (probe_expr, kept_expr, norm_op) in sides {
        let Scalar::Column(si, col, col_kind) = *probe_expr else {
            continue;
        };
        if si != side_ordinal(probed_side) || source_mask(kept_expr) != Some(kept_mask) {
            continue;
        }
        if norm_op == Comparator::Equal && scalar_kind(kept_expr) == Some(col_kind) {
            eqs.push(BandEq {
                probed_col: col,
                kept_expr,
                original: conjunct,
            });
            return BandPlacement::Placed;
        }
        let domain = match col_kind {
            CellKind::Number => Some(BandDomain::Signed),
            CellKind::Node | CellKind::Span => Some(BandDomain::Unsigned),
            CellKind::Symbol | CellKind::File | CellKind::Flag => None,
        };
        if matches!(
            norm_op,
            Comparator::Less
                | Comparator::LessOrEqual
                | Comparator::Greater
                | Comparator::GreaterOrEqual
        ) && let Some(band_domain) = domain
        {
            match band {
                None => {
                    *band = Some(BandSlot {
                        column: col,
                        kind: col_kind,
                        domain: band_domain,
                        bounds: vec![BandBound {
                            op: norm_op,
                            kept_expr,
                            original: conjunct,
                        }],
                    });
                    return BandPlacement::Placed;
                }
                Some(slot) if slot.column == col => {
                    slot.bounds.push(BandBound {
                        op: norm_op,
                        kept_expr,
                        original: conjunct,
                    });
                    return BandPlacement::Placed;
                }
                Some(_) => {}
            }
        }
    }
    BandPlacement::Residual
}

/// Decompose a two-source select condition for sorted-band execution with `probed_side` sorted.
pub(crate) fn classify_band(condition: &Scalar, probed_side: BandSide) -> Option<BandShape<'_>> {
    if has_fallible(condition) == Fallibility::Fallible {
        return None;
    }
    let kept_side = side_opposite(probed_side);
    let kept_mask = side_mask(kept_side);
    let probed_mask = side_mask(probed_side);
    let mut conjuncts = Vec::new();
    flatten_conjuncts(condition, &mut conjuncts);
    let mut constants = Vec::new();
    let mut kept_filters = Vec::new();
    let mut probed_filters = Vec::new();
    let mut eqs = Vec::new();
    let mut band: Option<BandSlot<'_>> = None;
    let mut rest = Vec::new();

    for conjunct in conjuncts {
        let mask = source_mask(conjunct)?;
        if mask == SourceMask(0) {
            constants.push(conjunct);
        } else if mask == kept_mask {
            kept_filters.push(conjunct);
        } else if mask == probed_mask {
            probed_filters.push(conjunct);
        } else if place_band_compare(conjunct, probed_side, kept_mask, &mut eqs, &mut band)
            == BandPlacement::Residual
        {
            rest.push(conjunct);
        } else {
            // Placed into `eqs` or `band`.
        }
    }
    let slot = band?;
    Some(BandShape {
        kept_side,
        probed_side,
        constants,
        kept_filters,
        probed_filters,
        eqs,
        band_col: slot.column,
        band_kind: slot.kind,
        band_domain: slot.domain,
        bounds: slot.bounds,
        rest,
    })
}

/// Evaluate every predicate in `preds` against `rows`, returning `Holds` iff all hold.
fn all_hold(
    preds: &[&Scalar],
    rows: &[RowNumber],
    eval: &mut impl FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
) -> Result<ConjunctVerdict, OperatorFault> {
    for pred in preds {
        if verdict(eval(pred, rows)?) != PredicateOutcome::Holds {
            return Ok(ConjunctVerdict::Fails);
        }
    }
    Ok(ConjunctVerdict::Holds)
}

/// Pick the best indexable single-source candidate (`col = lit` or `col IN [...]`) among `preds`.
fn best_single_candidate(preds: &[&Scalar], side: BandSide) -> Option<Candidates> {
    let source_ordinal = side_ordinal(side);
    let mut best: Option<((u8, u8, u8, usize), Candidates)> = None;
    for pred in preds {
        let Some(scored) = single_source_candidate(pred, source_ordinal) else {
            continue;
        };
        let (non_file, is_literal, inv_len) = match &scored.candidate {
            Candidates::Literal { .. } => (u8::from(scored.priority.0 > 0), 1_u8, usize::MAX),
            Candidates::Member { keys, .. } => (
                u8::from(scored.priority.0 > 0),
                0_u8,
                usize::MAX - keys.len(),
            ),
            Candidates::All | Candidates::Pair { .. } => continue,
        };
        let score = (non_file, is_literal, scored.priority.0, inv_len);
        if best.as_ref().is_none_or(|(prev, _)| score > *prev) {
            best = Some((score, scored.candidate));
        }
    }
    best.map(|(_, candidate)| candidate)
}

/// Collect the rows of `source` that satisfy `preds`, using `rows_of` when an indexable predicate exists.
fn collect_filtered_rows<S>(
    source: &S,
    side: BandSide,
    preds: &[&Scalar],
    eval: &mut impl FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
) -> Result<Vec<RowNumber>, OperatorFault>
where
    S: TableRead,
{
    let mut cur = [RowNumber::from(0); 2];
    if preds.is_empty() {
        return Ok(row_numbers(source.rows())?.collect());
    }
    if let Some(candidate) = best_single_candidate(preds, side) {
        let mut initial = Vec::new();
        match candidate {
            Candidates::Literal { column, key } => {
                initial.extend_from_slice(source.rows_of(column, key).0);
            }
            Candidates::Member { column, keys } => {
                for &key in keys.as_ref() {
                    initial.extend_from_slice(source.rows_of(column, key.0.into()).0);
                }
                initial.sort_unstable();
                initial.dedup();
            }
            Candidates::All | Candidates::Pair { .. } => {}
        }
        let mut kept = Vec::with_capacity(initial.len());
        for row in initial {
            set_side(&mut cur, side, row);
            if all_hold(preds, &cur, eval)? == ConjunctVerdict::Holds {
                kept.push(row);
            }
        }
        return Ok(kept);
    }
    let mut kept = Vec::new();
    for row in row_numbers(source.rows())? {
        set_side(&mut cur, side, row);
        if all_hold(preds, &cur, eval)? == ConjunctVerdict::Holds {
            kept.push(row);
        }
    }
    Ok(kept)
}

/// Decide whether a two-source select should use sorted-band and select its plan.
fn select_band_plan<'a, S>(
    select: &'a Selection,
    args_probe: &ProbeMark,
    sources: &PairSources<'_, S>,
) -> Option<BandPlan<'a>>
where
    S: TableRead,
{
    if select.multiplicity != Multiplicity::All
        || has_fallible(&select.condition) == Fallibility::Fallible
    {
        return None;
    }
    match args_probe {
        ProbeMark::Probed(index) if usize::from(*index) == 0 => {
            classify_band(&select.condition, BandSide::Left).map(|shape| BandPlan {
                shape,
                stop: ProbeStop::StopOnFirst,
            })
        }
        ProbeMark::Probed(index) if usize::from(*index) == 1 => {
            classify_band(&select.condition, BandSide::Right).map(|shape| BandPlan {
                shape,
                stop: ProbeStop::StopOnFirst,
            })
        }
        ProbeMark::Unmarked | ProbeMark::Filtered(_) | ProbeMark::Probed(_) => {
            let has_strong_eq = match &select.candidates {
                Candidates::Pair { left, .. } => {
                    let mut conjuncts = Vec::new();
                    flatten_conjuncts(&select.condition, &mut conjuncts);
                    conjuncts.iter().any(|conj| {
                        matches!(
                            conj,
                            Scalar::Compare(Comparator::Equal, lhs_op, rhs_op)
                            if matches!(
                                (lhs_op.as_ref(), rhs_op.as_ref()),
                                (Scalar::Column(src0, col0, kind0), Scalar::Column(src1, _, kind1))
                                | (Scalar::Column(src1, _, kind1), Scalar::Column(src0, col0, kind0))
                                if usize::from(*src0) == 0
                                    && usize::from(*src1) == 1
                                    && *col0 == *left
                                    && kind0 == kind1
                                    && *kind0 != CellKind::File
                            )
                        )
                    })
                }
                Candidates::All | Candidates::Literal { .. } | Candidates::Member { .. } => false,
            };
            if has_strong_eq {
                return None;
            }
            let shape = match (
                classify_band(&select.condition, BandSide::Right),
                classify_band(&select.condition, BandSide::Left),
            ) {
                (Some(shape_rhs), Some(shape_lhs)) => {
                    if usize::from(sources.rhs.rows()) < usize::from(sources.lhs.rows()) {
                        shape_lhs
                    } else {
                        shape_rhs
                    }
                }
                (Some(chosen), None) | (None, Some(chosen)) => chosen,
                (None, None) => return None,
            };
            Some(BandPlan {
                shape,
                stop: ProbeStop::Exhaustive,
            })
        }
    }
}

/// Partitioned, sorted probed rows and hash-key run index.
struct BandIndex {
    /// Probed rows sorted by `(key, order, row)`.
    layout: Vec<BandEntry>,
    /// Contiguous slice ranges per `BandKey` when `eqs` is non-empty.
    runs: Option<FxHashMap<BandKey, RunRange>>,
}

/// Compute the partition hash directly from probed equality columns without copying cells.
fn hash_probed_row<S>(probed_source: &S, eqs: &[BandEq<'_>], row: RowNumber) -> Option<BandKey>
where
    S: TableRead,
{
    match eqs {
        [] => Some(BandKey(0)),
        [only] => {
            let word = u64::from(probed_source.column(only.probed_col).at(row));
            (word != u64::MAX).then_some(BandKey(word))
        }
        many => {
            let mut hasher = rustc_hash::FxHasher::default();
            for eq in many {
                let word = u64::from(probed_source.column(eq.probed_col).at(row));
                if word == u64::MAX {
                    return None;
                }
                hasher.write_u64(word);
            }
            Some(BandKey(hasher.finish()))
        }
    }
}

/// Compute the partition hash directly from kept-side equality expressions without copying cells.
fn hash_kept_row(
    eqs: &[BandEq<'_>],
    cur: [RowNumber; 2],
    eval: &mut impl FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
) -> Result<Option<BandKey>, OperatorFault> {
    match eqs {
        [] => Ok(Some(BandKey(0))),
        [only] => {
            let word = u64::from(eval(only.kept_expr, &cur)?.1);
            Ok((word != u64::MAX).then_some(BandKey(word)))
        }
        many => {
            let mut hasher = rustc_hash::FxHasher::default();
            for eq in many {
                let word = u64::from(eval(eq.kept_expr, &cur)?.1);
                if word == u64::MAX {
                    return Ok(None);
                }
                hasher.write_u64(word);
            }
            Ok(Some(BandKey(hasher.finish())))
        }
    }
}

/// Build the sorted probed layout and hash-key run index.
fn build_band_index<S>(
    probed_source: &S,
    probed_rows: &[RowNumber],
    shape: &BandShape<'_>,
) -> BandIndex
where
    S: TableRead,
{
    let band_cursor = probed_source.column(shape.band_col);
    let mut layout = Vec::with_capacity(probed_rows.len());
    for &row in probed_rows {
        let Some(key) = hash_probed_row(probed_source, &shape.eqs, row) else {
            continue;
        };
        let band_word = band_cursor.at(row);
        if u64::from(band_word) == u64::MAX {
            continue;
        }
        layout.push(BandEntry {
            key,
            order: to_band_ord(shape.band_domain, band_word),
            row,
        });
    }
    layout.sort_unstable();
    let runs = if shape.eqs.is_empty() {
        None
    } else {
        let mut map = FxHashMap::default();
        let mut start = 0_usize;
        while let Some(entry) = layout.get(start) {
            let key = entry.key;
            let mut end = start + 1;
            while layout.get(end).is_some_and(|next| next.key == key) {
                end += 1;
            }
            let _prior = map.insert(
                key,
                RunRange {
                    start: Count::from(start),
                    end: Count::from(end),
                },
            );
            start = end;
        }
        Some(map)
    };
    BandIndex { layout, runs }
}

/// Computed inclusive `[lo, hi]` search range and whether any mixed-kind bound needs re-evaluation.
struct SearchBounds {
    /// Inclusive lower bound in mapped signed order.
    lo: BandOrder,
    /// Inclusive upper bound in mapped signed order.
    hi: BandOrder,
    /// Whether any bound had a mismatched cell kind and must be checked per candidate.
    kind_match: BoundKindMatch,
}

/// Evaluate all inequality bounds for one kept row, returning `None` if the band is provably empty.
fn compute_bounds(
    shape: &BandShape<'_>,
    cur: [RowNumber; 2],
    eval: &mut impl FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
) -> Result<Option<SearchBounds>, OperatorFault> {
    let (mut lo, mut hi) = (i64::MIN, i64::MAX);
    let mut kind_match = BoundKindMatch::Uniform;
    for bound in &shape.bounds {
        let val = eval(bound.kept_expr, &cur)?;
        if u64::from(val.1) == u64::MAX {
            return Ok(None);
        }
        if val.0 != shape.band_kind {
            kind_match = BoundKindMatch::Mixed;
            continue;
        }
        let bound_val = to_band_ord(shape.band_domain, val.1).0;
        match bound.op {
            Comparator::Greater => {
                if let Some(next) = bound_val.checked_add(1) {
                    lo = lo.max(next);
                } else {
                    return Ok(None);
                }
            }
            Comparator::GreaterOrEqual => lo = lo.max(bound_val),
            Comparator::Less => {
                if let Some(prev) = bound_val.checked_sub(1) {
                    hi = hi.min(prev);
                } else {
                    return Ok(None);
                }
            }
            Comparator::LessOrEqual => hi = hi.min(bound_val),
            Comparator::Equal | Comparator::NotEqual => {}
        }
    }
    if lo > hi {
        return Ok(None);
    }
    Ok(Some(SearchBounds {
        lo: BandOrder(lo),
        hi: BandOrder(hi),
        kind_match,
    }))
}

/// Verify multi-key equality rechecks, mixed-kind bounds, and residual predicates for one candidate.
fn candidate_holds(
    shape: &BandShape<'_>,
    kind_match: BoundKindMatch,
    cur_pair: [RowNumber; 2],
    eval: &mut impl FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
) -> Result<ConjunctVerdict, OperatorFault> {
    if shape.eqs.len() > 1 {
        for eq in &shape.eqs {
            if verdict(eval(eq.original, &cur_pair)?) != PredicateOutcome::Holds {
                return Ok(ConjunctVerdict::Fails);
            }
        }
    }
    if kind_match == BoundKindMatch::Mixed {
        for bound in &shape.bounds {
            if verdict(eval(bound.original, &cur_pair)?) != PredicateOutcome::Holds {
                return Ok(ConjunctVerdict::Fails);
            }
        }
    }
    all_hold(&shape.rest, &cur_pair, eval)
}

/// Choose the single matching probed row for a `StopOnFirst` semi-join within `band_slice`.
fn pick_semi_match(
    shape: &BandShape<'_>,
    band_slice: &[BandEntry],
    probed_access: ProbedAccess,
    kind_match: BoundKindMatch,
    cur: &mut [RowNumber; 2],
    eval: &mut impl FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
) -> Result<Option<RowNumber>, OperatorFault> {
    if probed_access == ProbedAccess::KeptOnly
        && shape.eqs.len() <= 1
        && kind_match == BoundKindMatch::Uniform
        && shape.rest.is_empty()
    {
        return Ok(band_slice.first().map(|entry| entry.row));
    }
    if probed_access == ProbedAccess::KeptOnly {
        for entry in band_slice {
            set_side(cur, shape.probed_side, entry.row);
            if candidate_holds(shape, kind_match, *cur, eval)? == ConjunctVerdict::Holds {
                return Ok(Some(entry.row));
            }
        }
        return Ok(None);
    }
    let mut best: Option<RowNumber> = None;
    for entry in band_slice {
        if best.is_some_and(|prior| entry.row >= prior) {
            continue;
        }
        set_side(cur, shape.probed_side, entry.row);
        if candidate_holds(shape, kind_match, *cur, eval)? == ConjunctVerdict::Holds {
            best = Some(entry.row);
        }
    }
    Ok(best)
}

/// Probe `index` for every surviving `kept_row`, emitting matching row pairs via `emit`.
fn probe_band_rows<E>(
    select: &Selection,
    plan: &BandPlan<'_>,
    index: &BandIndex,
    kept_rows: &[RowNumber],
    eval: &mut E,
    emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
) -> Result<(), OperatorFault>
where
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    let shape = &plan.shape;
    let probed_access = values_use_source(&select.values, shape.probed_side);
    let mut matched_pairs: Vec<MatchedPair> = Vec::new();
    let mut per_row_probed: Vec<RowNumber> = Vec::new();

    for &kept_row in kept_rows {
        let mut cur = [RowNumber::from(0); 2];
        set_side(&mut cur, shape.kept_side, kept_row);
        let Some(key) = hash_kept_row(&shape.eqs, cur, eval)? else {
            continue;
        };
        let run_slice: &[BandEntry] = match &index.runs {
            None => &index.layout,
            Some(map) => {
                let Some(range) = map.get(&key) else {
                    continue;
                };
                index
                    .layout
                    .get(usize::from(range.start)..usize::from(range.end))
                    .unwrap_or(&[])
            }
        };
        let Some(bounds) = compute_bounds(shape, cur, eval)? else {
            continue;
        };
        let a0 = run_slice.partition_point(|entry| entry.order < bounds.lo);
        let a1 = run_slice.partition_point(|entry| entry.order <= bounds.hi);
        let band_slice = run_slice.get(a0..a1.max(a0)).unwrap_or(&[]);
        if band_slice.is_empty() {
            continue;
        }
        match plan.stop {
            ProbeStop::StopOnFirst => {
                if let Some(p_row) = pick_semi_match(
                    shape,
                    band_slice,
                    probed_access,
                    bounds.kind_match,
                    &mut cur,
                    eval,
                )? {
                    set_side(&mut cur, shape.probed_side, p_row);
                    emit(cur, eval)?;
                }
            }
            ProbeStop::Exhaustive => {
                per_row_probed.clear();
                for entry in band_slice {
                    set_side(&mut cur, shape.probed_side, entry.row);
                    if candidate_holds(shape, bounds.kind_match, cur, eval)?
                        == ConjunctVerdict::Holds
                    {
                        per_row_probed.push(entry.row);
                    }
                }
                match shape.kept_side {
                    BandSide::Left => {
                        per_row_probed.sort_unstable();
                        for &p_row in &per_row_probed {
                            emit([kept_row, p_row], eval)?;
                        }
                    }
                    BandSide::Right => {
                        for &p_row in &per_row_probed {
                            matched_pairs.push(MatchedPair {
                                left: p_row,
                                right: kept_row,
                            });
                        }
                    }
                }
            }
        }
    }
    if !matched_pairs.is_empty() {
        matched_pairs.sort_unstable();
        for pair in matched_pairs {
            emit([pair.left, pair.right], eval)?;
        }
    }
    Ok(())
}

/// Try to execute a two-source select via sorted-band join/semi-join.
pub(crate) fn try_run_band<S, E>(
    select: &Selection,
    args_probe: &ProbeMark,
    inputs: &[S],
    eval: &mut E,
    emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
) -> Result<BandHandled, OperatorFault>
where
    S: TableRead,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    let [lhs, rhs] = inputs else {
        return Ok(BandHandled::Fallback);
    };
    let sources = PairSources { lhs, rhs };
    let Some(plan) = select_band_plan(select, args_probe, &sources) else {
        return Ok(BandHandled::Fallback);
    };
    if usize::from(lhs.rows()) == 0 || usize::from(rhs.rows()) == 0 {
        return Ok(BandHandled::Handled);
    }
    if all_hold(&plan.shape.constants, &[RowNumber::from(0); 2], eval)? != ConjunctVerdict::Holds {
        return Ok(BandHandled::Handled);
    }
    let kept_source = match plan.shape.kept_side {
        BandSide::Left => lhs,
        BandSide::Right => rhs,
    };
    let probed_source = match plan.shape.probed_side {
        BandSide::Left => lhs,
        BandSide::Right => rhs,
    };
    let kept_rows = collect_filtered_rows(
        kept_source,
        plan.shape.kept_side,
        &plan.shape.kept_filters,
        eval,
    )?;
    if kept_rows.is_empty() {
        return Ok(BandHandled::Handled);
    }
    let probed_rows = collect_filtered_rows(
        probed_source,
        plan.shape.probed_side,
        &plan.shape.probed_filters,
        eval,
    )?;
    if probed_rows.is_empty() {
        return Ok(BandHandled::Handled);
    }
    let index = build_band_index(probed_source, &probed_rows, &plan.shape);
    if index.layout.is_empty() {
        return Ok(BandHandled::Handled);
    }
    probe_band_rows(select, &plan, &index, &kept_rows, eval, emit)?;
    Ok(BandHandled::Handled)
}

/// Bundled state for driving a pushed equijoin in either forward or reversed direction.
struct EquijoinPlan<'a, S> {
    /// Driving side.
    driver_side: BandSide,
    /// Partner side.
    partner_side: BandSide,
    /// Driving table reader.
    driver: &'a S,
    /// Partner table reader probed via `rows_of`.
    partner: &'a S,
    /// Key column on `driver`.
    driving_col: ColumnNumber,
    /// Key column on `partner`.
    partner_col: ColumnNumber,
    /// Single-source predicates on `driver`.
    driver_preds: &'a [&'a Scalar],
    /// Single-source predicates on `partner`.
    partner_preds: &'a [&'a Scalar],
    /// Pre-filtered driver rows when an indexable single-source predicate was available.
    driver_prefiltered: Option<Vec<RowNumber>>,
    /// Semi-join stop policy.
    stop: ProbeStop,
    /// Output ordering policy.
    order: OutputOrder,
}

/// Run a two-source equijoin with filter pushdown and smaller-side driving.
fn run_equijoin_pushed<S, E>(
    split: &SplitPair<'_>,
    keys: EquijoinKeys,
    stop_on_first: Option<PairDirection>,
    sources: &PairSources<'_, S>,
    eval: &mut E,
    emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
) -> Result<(), OperatorFault>
where
    S: TableRead,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    let PairSources { lhs, rhs } = *sources;
    let left_indexed =
        if !split.left.is_empty() && best_single_candidate(&split.left, BandSide::Left).is_some() {
            let rows = collect_filtered_rows(lhs, BandSide::Left, &split.left, eval)?;
            if rows.is_empty() {
                return Ok(());
            }
            Some(rows)
        } else {
            None
        };
    let right_indexed = if !split.right.is_empty()
        && best_single_candidate(&split.right, BandSide::Right).is_some()
    {
        let rows = collect_filtered_rows(rhs, BandSide::Right, &split.right, eval)?;
        if rows.is_empty() {
            return Ok(());
        }
        Some(rows)
    } else {
        None
    };
    let lhs_est = left_indexed
        .as_ref()
        .map_or_else(|| usize::from(lhs.rows()), Vec::len);
    let rhs_est = right_indexed
        .as_ref()
        .map_or_else(|| usize::from(rhs.rows()), Vec::len);
    let direction = stop_on_first.unwrap_or(if rhs_est < lhs_est {
        PairDirection::Reversed
    } else {
        PairDirection::Forward
    });
    let stop = if stop_on_first.is_some() {
        ProbeStop::StopOnFirst
    } else {
        ProbeStop::Exhaustive
    };
    let plan = match direction {
        PairDirection::Forward => EquijoinPlan {
            driver_side: BandSide::Left,
            partner_side: BandSide::Right,
            driver: lhs,
            partner: rhs,
            driving_col: keys.left,
            partner_col: keys.right,
            driver_preds: &split.left,
            partner_preds: &split.right,
            driver_prefiltered: left_indexed,
            stop,
            order: OutputOrder::Direct,
        },
        PairDirection::Reversed => EquijoinPlan {
            driver_side: BandSide::Right,
            partner_side: BandSide::Left,
            driver: rhs,
            partner: lhs,
            driving_col: keys.right,
            partner_col: keys.left,
            driver_preds: &split.right,
            partner_preds: &split.left,
            driver_prefiltered: right_indexed,
            stop,
            order: if stop == ProbeStop::Exhaustive {
                OutputOrder::ReorderByLeft
            } else {
                OutputOrder::Direct
            },
        },
    };
    execute_equijoin_plan(split, plan, eval, emit)
}

/// Drive the chosen `EquijoinPlan` and restore `(lhs, rhs)` encounter order when reversed.
fn execute_equijoin_plan<S, E>(
    split: &SplitPair<'_>,
    plan: EquijoinPlan<'_, S>,
    eval: &mut E,
    emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
) -> Result<(), OperatorFault>
where
    S: TableRead,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    let driving_key = plan.driver.column(plan.driving_col);
    let mut matched_pairs: Vec<MatchedPair> = Vec::new();
    let mut cur = [RowNumber::from(0); 2];

    let mut visit_driver =
        |d_row: RowNumber, filter: DriverFilter, eval_fn: &mut E| -> Result<(), OperatorFault> {
            if filter == DriverFilter::CheckDriver && !plan.driver_preds.is_empty() {
                set_side(&mut cur, plan.driver_side, d_row);
                if all_hold(plan.driver_preds, &cur, eval_fn)? != ConjunctVerdict::Holds {
                    return Ok(());
                }
            }
            let key = driving_key.at(d_row);
            if u64::from(key) == u64::MAX {
                return Ok(());
            }
            let p_rows = plan.partner.rows_of(plan.partner_col, key).0;
            if p_rows.is_empty() {
                return Ok(());
            }
            set_side(&mut cur, plan.driver_side, d_row);
            for &p_row in p_rows {
                set_side(&mut cur, plan.partner_side, p_row);
                if all_hold(plan.partner_preds, &cur, eval_fn)? != ConjunctVerdict::Holds
                    || all_hold(&split.cross, &cur, eval_fn)? != ConjunctVerdict::Holds
                {
                    continue;
                }
                match plan.order {
                    OutputOrder::ReorderByLeft => matched_pairs.push(MatchedPair {
                        left: cur[0],
                        right: cur[1],
                    }),
                    OutputOrder::Direct => emit(cur, eval_fn)?,
                }
                if plan.stop == ProbeStop::StopOnFirst {
                    break;
                }
            }
            Ok(())
        };

    if let Some(filtered) = plan.driver_prefiltered {
        for d_row in filtered {
            visit_driver(d_row, DriverFilter::AlreadyFiltered, eval)?;
        }
    } else {
        for d_row in row_numbers(plan.driver.rows())? {
            visit_driver(d_row, DriverFilter::CheckDriver, eval)?;
        }
    }
    if !matched_pairs.is_empty() {
        matched_pairs.sort_unstable();
        for pair in matched_pairs {
            emit([pair.left, pair.right], eval)?;
        }
    }
    Ok(())
}

/// Run a two-source Cartesian select after pushing single-source filters onto both sides.
fn run_cartesian_pushed<S, E>(
    split: &SplitPair<'_>,
    stop_on_first: Option<PairDirection>,
    sources: &PairSources<'_, S>,
    eval: &mut E,
    emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
) -> Result<(), OperatorFault>
where
    S: TableRead,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    let PairSources { lhs, rhs } = *sources;
    let left_rows = collect_filtered_rows(lhs, BandSide::Left, &split.left, eval)?;
    if left_rows.is_empty() {
        return Ok(());
    }
    let right_rows = collect_filtered_rows(rhs, BandSide::Right, &split.right, eval)?;
    if right_rows.is_empty() {
        return Ok(());
    }
    if stop_on_first == Some(PairDirection::Reversed) {
        for &r_row in &right_rows {
            for &l_row in &left_rows {
                let pair = [l_row, r_row];
                if all_hold(&split.cross, &pair, eval)? == ConjunctVerdict::Holds {
                    emit(pair, eval)?;
                    break;
                }
            }
        }
    } else {
        for &l_row in &left_rows {
            for &r_row in &right_rows {
                let pair = [l_row, r_row];
                if all_hold(&split.cross, &pair, eval)? == ConjunctVerdict::Holds {
                    emit(pair, eval)?;
                    if stop_on_first.is_some() {
                        break;
                    }
                }
            }
        }
    }
    Ok(())
}

/// Execute a two-source select with single-source filter pushdown, smaller-side equijoin drive,
/// and exact `(lhs, rhs)` encounter-order preservation.
pub(crate) fn run_pair_pushed<S, E>(
    select: &Selection,
    args_probe: &ProbeMark,
    lhs: &S,
    rhs: &S,
    eval: &mut E,
    emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
) -> Result<(), OperatorFault>
where
    S: TableRead,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    let Some(split) = split_pair(&select.condition) else {
        return Err(OperatorFault::ShapeMismatch);
    };
    if all_hold(&split.constants, &[RowNumber::from(0); 2], eval)? != ConjunctVerdict::Holds {
        return Ok(());
    }
    let stop_on_first = match args_probe {
        ProbeMark::Probed(index) if usize::from(*index) == 0 => Some(PairDirection::Reversed),
        ProbeMark::Probed(index) if usize::from(*index) == 1 => Some(PairDirection::Forward),
        ProbeMark::Unmarked | ProbeMark::Filtered(_) | ProbeMark::Probed(_) => None,
    };
    let sources = PairSources { lhs, rhs };
    match &select.candidates {
        Candidates::Pair { left, right } => run_equijoin_pushed(
            &split,
            EquijoinKeys {
                left: *left,
                right: *right,
            },
            stop_on_first,
            &sources,
            eval,
            emit,
        ),
        Candidates::All | Candidates::Literal { .. } | Candidates::Member { .. } => {
            run_cartesian_pushed(&split, stop_on_first, &sources, eval, emit)
        }
    }
}

/// Dispatch an eligible two-source select through sorted-band join or pushdown equijoin.
pub(crate) fn run_pair<S, E>(
    select: &Selection,
    args_probe: &ProbeMark,
    inputs: &[S],
    eval: &mut E,
    emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
) -> Result<BandHandled, OperatorFault>
where
    S: TableRead,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    let [lhs, rhs] = inputs else {
        return Ok(BandHandled::Fallback);
    };
    match try_run_band(select, args_probe, inputs, eval, emit)? {
        BandHandled::Handled => Ok(BandHandled::Handled),
        BandHandled::Fallback => {
            run_pair_pushed(select, args_probe, lhs, rhs, eval, emit)?;
            Ok(BandHandled::Handled)
        }
    }
}

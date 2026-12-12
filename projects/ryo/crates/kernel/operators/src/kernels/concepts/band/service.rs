// ignore: idiomatic.arch/file-length - sorted-band join and two-source pushdown equijoin share band classification, filtered-row collection, and pair driving as one cohesive module
//! Sorted-band join/semi-join and two-source filter pushdown execution without collaborator params.
use super::schema::{
    BandBound, BandDomain, BandEq, BandHandled, BandShape, BandSide, PairContext, PairPhase,
    SourceSharing, SplitPair,
};
use crate::compare::collections::functions::interface::FunctionOperation;
use crate::compare::schema::ScalarCell;
use crate::compare::service::{scalar_function, verdict};
use crate::compare::types::{Comparator, PredicateOutcome, Scalar};
use crate::kernels::concepts::flat_eval::schema::{FlatCheck, FlatChecks, FlatVerdict};
use crate::kernels::concepts::flat_eval::service::{
    bind_checks, bind_cross_checks, bind_tagged_checks, compile_checks, eval_checks,
};
use crate::kernels::concepts::select_plan::schema::{
    CachedCandidate, CachedCrossEq, CandidateKind, CandidateRank, CompiledPairPlan,
    CompiledSelectPlan, DomainTier, FileOnlyCross, TaggedCheckSpec,
};
use crate::kernels::concepts::select_plan::service::{cross_equality_spec, has_band_inequality};
use crate::operator_catalog::collections::operators::select::types::{Candidates, Selection};
use crate::operator_catalog::concepts::arguments::types::ProbeMark;
use crate::operator_catalog::concepts::columns::service::row_numbers;
use crate::operator_catalog::concepts::select_execution::service::{
    Fallibility, PairDirection, SourceMask, flatten_conjuncts, has_fallible,
    single_source_candidate, source_mask,
};
use crate::operator_catalog::errors::OperatorFault;
use rustc_hash::FxHashMap;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead as _, Count, KeyReach, RowHit, RowNumber,
    TableRead,
};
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

/// Target selection, probe mark, and optional cached compiled plan for two-source execution.
#[derive(Clone, Copy)]
pub(crate) struct BandPairTarget<'a> {
    /// Bound selection recipe.
    pub select: &'a Selection,
    /// Probe mark specifying optional semi-join direction.
    pub probe: &'a ProbeMark,
    /// Optional compiled `Select` plan from `StepRecipe::select_plan`.
    pub plan: Option<&'a CompiledSelectPlan>,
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

/// Maximum contiguous partner row count scanned linearly regardless of driver size.
const SMALL_PARTNER_SCAN_LIMIT: usize = 32;

/// Maximum `driver_rows * partner_rows` product scanned linearly before building a postings index.
const SMALL_PAIR_PRODUCT_LIMIT: usize = 2_048;

/// Maximum driver row count for extended single-use partner linear scans.
const SINGLE_USE_SMALL_DRIVER_LIMIT: usize = 2;

/// Maximum partner row count for extended single-use linear scans with `<= 2` driver rows.
const SINGLE_USE_PARTNER_SCAN_LIMIT: usize = 2_048;

/// Maximum contiguous shared single-source row count scanned linearly in `collect_filtered_rows`.
const SMALL_FILTER_SCAN_LIMIT: usize = 128;

/// Maximum key count in a `Member` predicate linearly scanned on a `SingleUse` source.
const SINGLE_USE_MEMBER_SCAN_LIMIT: usize = 8;

/// Minimum `EveryPiece` cross-file partner row count required to flip to build-small / scan-large.
const ASYMMETRIC_SCAN_MIN_PARTNER: usize = 4_096;

/// Partition flattened two-source conjuncts into constant, left-only, right-only, and cross-source groups.
pub(crate) fn split_pair(condition: &Scalar) -> Option<SplitPair<'_>> {
    let mut split = SplitPair {
        constants: Vec::new(),
        left: Vec::new(),
        right: Vec::new(),
        cross: Vec::new(),
    };
    if !matches!(condition, Scalar::And(..)) {
        match source_mask(condition)?.0 {
            0 => split.constants.push(condition),
            1 => split.left.push(condition),
            2 => split.right.push(condition),
            _ => split.cross.push(condition),
        }
        return Some(split);
    }
    let mut conjuncts = Vec::new();
    flatten_conjuncts(condition, &mut conjuncts);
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
#[cfg(test)]
pub(crate) fn classify_band(condition: &Scalar, probed_side: BandSide) -> Option<BandShape<'_>> {
    classify_band_for_phase(condition, probed_side, PairPhase::CrossFile)
}

/// Decompose a two-source select condition for sorted-band execution, eliding redundant
/// `CellKind::File` equalities when running in `PairPhase::SingleFileClean`.
fn classify_band_for_phase(
    condition: &Scalar,
    probed_side: BandSide,
    phase: PairPhase,
) -> Option<BandShape<'_>> {
    if has_fallible(condition) == Fallibility::Fallible {
        return None;
    }
    let elide_file_eq = phase == PairPhase::SingleFileClean;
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
        } else if elide_file_eq
            && cross_equality_spec(conjunct).is_some_and(|eq| eq.kind == CellKind::File)
        {
            // Constant open-file equality holds unconditionally in SingleFileClean.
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

/// Selected single-source candidate paired with its index in the source predicate slice.
struct IndexedCandidate {
    /// Position of the chosen predicate in `preds`.
    index: Count,
    /// Indexable candidate scan.
    candidate: Candidates,
}

/// Scored single-source candidate retained while scanning predicates.
struct BestCandidate {
    /// Comparison score.
    score: CandidateRank,
    /// Position of the winning predicate in `preds`.
    index: Count,
    /// Winning indexable candidate.
    candidate: Candidates,
}

/// Pick the best indexable single-source candidate (`col = lit` or `col IN [...]`) among `preds`,
/// returning its index in `preds` alongside the candidate.
fn best_single_candidate(preds: &[&Scalar], side: BandSide) -> Option<IndexedCandidate> {
    let source_ordinal = side_ordinal(side);
    let mut best: Option<BestCandidate> = None;
    for (idx, pred) in preds.iter().enumerate() {
        let Some(scored) = single_source_candidate(pred, source_ordinal) else {
            continue;
        };
        let tier = if scored.priority.0 > 0 {
            DomainTier::NonFile
        } else {
            DomainTier::File
        };
        let (kind, inv_len) = match &scored.candidate {
            Candidates::Literal { .. } => (CandidateKind::Literal, Count::from(usize::MAX)),
            Candidates::Member { keys, .. } => {
                (CandidateKind::Member, Count::from(usize::MAX - keys.len()))
            }
            Candidates::All | Candidates::Pair { .. } => continue,
        };
        let score = CandidateRank {
            tier,
            kind,
            priority: scored.priority,
            inv_len,
        };
        if best.as_ref().is_none_or(|prev| score > prev.score) {
            best = Some(BestCandidate {
                score,
                index: Count::from(idx),
                candidate: scored.candidate,
            });
        }
    }
    best.map(|found| IndexedCandidate {
        index: found.index,
        candidate: found.candidate,
    })
}

/// Remove single-source conjuncts on `(side, bucket_col)` already guaranteed by `select_bucket`.
fn strip_bucketed<'b, 'a>(
    preds: &'b [&'a Scalar],
    side: BandSide,
    bucket_col: Option<ColumnNumber>,
) -> std::borrow::Cow<'b, [&'a Scalar]> {
    use crate::operator_catalog::concepts::select_execution::service::{
        ColumnWordsMatch, column_symbol_constraint,
    };
    let Some(column) = bucket_col else {
        return std::borrow::Cow::Borrowed(preds);
    };
    let source_ordinal = side_ordinal(side);
    std::borrow::Cow::Owned(
        preds
            .iter()
            .copied()
            .filter(|pred| {
                column_symbol_constraint(pred, source_ordinal, column) != ColumnWordsMatch::Matched
            })
            .collect(),
    )
}

/// Single-source filter specification: either raw conjuncts or precompiled zero-alloc tagged specs.
#[derive(Clone, Copy)]
enum SideFilter<'a, 'b> {
    /// Raw conjuncts (used by sorted-band and uncached fallback).
    Raw(&'b [&'a Scalar]),
    /// Precompiled tagged specs from `CompiledPairPlan`.
    Compiled {
        /// Precompiled single-source checks for this side.
        specs: &'b [TaggedCheckSpec],
        /// Optional bucketed column already enforced by `select_bucket`.
        bucket: Option<ColumnNumber>,
        /// Primary best indexable candidate on this side.
        candidate: Option<&'b CachedCandidate>,
        /// Secondary best candidate on a different column when `bucket` elides `candidate`.
        alt_candidate: Option<&'b CachedCandidate>,
        /// Root `select.condition` for `MemberSet` and fallback path resolution.
        root: &'a Scalar,
    },
}

/// Cross-source residual filter specification: either raw conjuncts or precompiled slices.
#[derive(Clone, Copy)]
enum CrossFilter<'a, 'b> {
    /// Raw cross conjuncts (uncached fallback).
    Raw(&'b [&'a Scalar]),
    /// Precompiled cross-check slices from `CompiledPairPlan`.
    Compiled {
        /// Precompiled pair plan.
        plan: &'b CompiledPairPlan,
        /// Root `select.condition`.
        root: &'a Scalar,
    },
}

/// Active indexable single-source candidate, borrowed when from `CompiledPairPlan`.
enum ActiveCandidate<'b> {
    /// Zero-clone borrowed candidate from `CompiledPairPlan`.
    Borrowed(&'b CachedCandidate),
    /// Freshly extracted candidate from raw predicates.
    Owned(IndexedCandidate),
}

/// Whether a side filter still has active predicates after bucket elision.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FilterActivity {
    /// Zero predicates remain to evaluate.
    Empty,
    /// At least one predicate remains to evaluate.
    Active,
}

/// Report whether `filter` has surviving predicates after bucket elision.
fn side_filter_activity(filter: SideFilter<'_, '_>) -> FilterActivity {
    let active = match filter {
        SideFilter::Raw(preds) => !preds.is_empty(),
        SideFilter::Compiled { specs, bucket, .. } => specs
            .iter()
            .any(|tagged| bucket.is_none_or(|col| tagged.bucket_col != Some(col))),
    };
    if active {
        FilterActivity::Active
    } else {
        FilterActivity::Empty
    }
}

/// Pick the best active indexable candidate for `filter` on `side`.
fn side_filter_candidate<'b>(
    filter: SideFilter<'_, 'b>,
    side: BandSide,
) -> Option<ActiveCandidate<'b>> {
    match filter {
        SideFilter::Raw(preds) => best_single_candidate(preds, side).map(ActiveCandidate::Owned),
        SideFilter::Compiled {
            bucket,
            candidate,
            alt_candidate,
            ..
        } => candidate
            .filter(|cand| bucket != Some(cand.column))
            .or(alt_candidate)
            .map(ActiveCandidate::Borrowed),
    }
}

/// Bind `filter` into stack-inline `FlatChecks`, optionally excluding `skip_pred_index`.
fn bind_side_filter<'a, C>(
    filter: SideFilter<'a, '_>,
    skip_pred_index: Option<Count>,
    columns: &'a [&'a [C]],
) -> FlatChecks<'a, C>
where
    C: ryo_table::ColumnRead,
{
    match filter {
        SideFilter::Raw(preds) => {
            if let Some(skip) = skip_pred_index {
                let skip_idx = usize::from(skip);
                let residual = preds
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, &pred)| (idx != skip_idx).then_some(pred))
                    .collect::<Vec<_>>();
                FlatChecks::from_vec(compile_checks(&residual, columns))
            } else {
                FlatChecks::from_vec(compile_checks(preds, columns))
            }
        }
        SideFilter::Compiled {
            specs,
            bucket,
            root,
            ..
        } => bind_tagged_checks(specs, bucket, skip_pred_index, root, columns),
    }
}

/// Bind residual cross-source checks for `cross` according to `key_match` and `phase`.
fn bind_cross_filter<'a, C>(
    cross: CrossFilter<'a, '_>,
    keys: Option<EquijoinKeys>,
    key_match: KeyMatchKind,
    phase: PairPhase,
    columns: &'a [&'a [C]],
) -> FlatChecks<'a, C>
where
    C: ryo_table::ColumnRead,
{
    let clean = phase == PairPhase::SingleFileClean;
    match cross {
        CrossFilter::Raw(preds) => {
            if let Some(eq_keys) = keys {
                let residual = residual_cross_preds(preds, eq_keys, key_match, phase);
                FlatChecks::from_vec(compile_checks(&residual, columns))
            } else if clean {
                let filtered = preds
                    .iter()
                    .copied()
                    .filter(|conj| {
                        cross_equality_spec(conj).is_none_or(|eq| eq.kind != CellKind::File)
                    })
                    .collect::<Vec<_>>();
                FlatChecks::from_vec(compile_checks(&filtered, columns))
            } else {
                FlatChecks::from_vec(compile_checks(preds, columns))
            }
        }
        CrossFilter::Compiled { plan, root } => {
            let elide_primary = if keys.is_some() && key_match == KeyMatchKind::ExactSingle {
                ryo_tree::Presence::Present
            } else {
                ryo_tree::Presence::Absent
            };
            let elide_file = if clean {
                ryo_tree::Presence::Present
            } else {
                ryo_tree::Presence::Absent
            };
            bind_cross_checks(&plan.cross_checks, elide_primary, elide_file, root, columns)
        }
    }
}

/// Collect the rows of `source` that satisfy `filter`, skipping index builds on single-use or small sources.
fn collect_filtered_rows<S>(
    source: &S,
    side: BandSide,
    filter: SideFilter<'_, '_>,
    ctx: PairContext<'_, S::Cursor<'_>>,
    eval: &mut impl FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
) -> Result<Vec<RowNumber>, OperatorFault>
where
    S: TableRead,
{
    let mut cur = [RowNumber::from(0); 2];
    if side_filter_activity(filter) == FilterActivity::Empty {
        return Ok(row_numbers(source.rows())?.collect());
    }
    let side_idx = usize::from(side_ordinal(side));
    let (sharing, reach) = match side {
        BandSide::Left => (ctx.sharing[0], ctx.reaches[0]),
        BandSide::Right => (ctx.sharing[1], ctx.reaches[1]),
    };
    if let Some(found) = side_filter_candidate(filter, side) {
        let (cand_idx, candidate) = match &found {
            ActiveCandidate::Borrowed(cached) => (cached.pred_index, &cached.candidate),
            ActiveCandidate::Owned(indexed) => (indexed.index, &indexed.candidate),
        };
        let can_scan_linear = reach == KeyReach::EveryPiece
            && (ctx.phase == PairPhase::CrossFile
                || match candidate {
                    Candidates::Literal { column, .. } | Candidates::Member { column, .. } => ctx
                        .columns
                        .get(side_idx)
                        .and_then(|cols| {
                            cols.get(usize::try_from(u32::from(*column)).unwrap_or(usize::MAX))
                        })
                        .is_some_and(|cursor| {
                            matches!(cursor.direct_slice(), ryo_table::DirectSlice::Contiguous(_))
                        }),
                    Candidates::All | Candidates::Pair { .. } => false,
                });
        let single_use_linear = sharing == SourceSharing::SingleUse
            && match candidate {
                Candidates::Literal { .. } => true,
                Candidates::Member { keys, .. } => keys.len() <= SINGLE_USE_MEMBER_SCAN_LIMIT,
                Candidates::All | Candidates::Pair { .. } => false,
            };
        let skip_index = can_scan_linear
            && (single_use_linear || usize::from(source.rows()) <= SMALL_FILTER_SCAN_LIMIT);
        if !skip_index {
            let mut initial = Vec::new();
            match candidate {
                Candidates::Literal { column, key } => {
                    source.matching(*column, *key, &mut initial);
                }
                Candidates::Member { column, keys } => {
                    for &key in keys.as_ref() {
                        let _hit = source.find(*column, key.0.into(), |row| {
                            initial.push(row);
                            RowHit::Miss
                        });
                    }
                    initial.sort_unstable();
                    initial.dedup();
                }
                Candidates::All | Candidates::Pair { .. } => {}
            }
            let checks = bind_side_filter(filter, Some(cand_idx), ctx.columns);
            if checks.state() == ryo_tree::Presence::Absent {
                return Ok(initial);
            }
            let mut kept = Vec::with_capacity(initial.len());
            for row in initial {
                set_side(&mut cur, side, row);
                if eval_checks(checks.as_slice(), &cur, eval)? == FlatVerdict::Holds {
                    kept.push(row);
                }
            }
            return Ok(kept);
        }
    }
    let checks = bind_side_filter(filter, None, ctx.columns);
    if checks.state() == ryo_tree::Presence::Absent {
        return Ok(row_numbers(source.rows())?.collect());
    }
    let mut kept = Vec::new();
    for row in row_numbers(source.rows())? {
        set_side(&mut cur, side, row);
        if eval_checks(checks.as_slice(), &cur, eval)? == FlatVerdict::Holds {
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
    phase: PairPhase,
) -> Option<BandPlan<'a>>
where
    S: TableRead,
{
    if has_band_inequality(&select.condition) == ryo_tree::Presence::Absent
        || has_fallible(&select.condition) == Fallibility::Fallible
    {
        return None;
    }
    match args_probe {
        ProbeMark::Probed(index) if usize::from(*index) == 0 => {
            classify_band_for_phase(&select.condition, BandSide::Left, phase).map(|shape| {
                BandPlan {
                    shape,
                    stop: ProbeStop::StopOnFirst,
                }
            })
        }
        ProbeMark::Probed(index) if usize::from(*index) == 1 => {
            classify_band_for_phase(&select.condition, BandSide::Right, phase).map(|shape| {
                BandPlan {
                    shape,
                    stop: ProbeStop::StopOnFirst,
                }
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
                classify_band_for_phase(&select.condition, BandSide::Right, phase),
                classify_band_for_phase(&select.condition, BandSide::Left, phase),
            ) {
                (Some(shape_rhs), Some(shape_lhs)) => {
                    if usize::from(sources.lhs.rows()) < usize::from(sources.rhs.rows()) {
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

/// Verify multi-key equality rechecks, mixed-kind bounds, and compiled residual predicates for one candidate.
fn candidate_holds<C>(
    shape: &BandShape<'_>,
    rest_checks: &[FlatCheck<'_, C>],
    kind_match: BoundKindMatch,
    cur_pair: [RowNumber; 2],
    eval: &mut impl FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
) -> Result<ConjunctVerdict, OperatorFault>
where
    C: ryo_table::ColumnRead,
{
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
    if eval_checks(rest_checks, &cur_pair, eval)? == FlatVerdict::Holds {
        Ok(ConjunctVerdict::Holds)
    } else {
        Ok(ConjunctVerdict::Fails)
    }
}

/// Choose the single matching probed row for a `StopOnFirst` semi-join within `band_slice`.
fn pick_semi_match<C>(
    shape: &BandShape<'_>,
    rest_checks: &[FlatCheck<'_, C>],
    band_slice: &[BandEntry],
    probed_access: ProbedAccess,
    kind_match: BoundKindMatch,
    cur: &mut [RowNumber; 2],
    eval: &mut impl FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
) -> Result<Option<RowNumber>, OperatorFault>
where
    C: ryo_table::ColumnRead,
{
    if probed_access == ProbedAccess::KeptOnly
        && shape.eqs.len() <= 1
        && kind_match == BoundKindMatch::Uniform
        && rest_checks.is_empty()
    {
        return Ok(band_slice.first().map(|entry| entry.row));
    }
    if probed_access == ProbedAccess::KeptOnly {
        for entry in band_slice {
            set_side(cur, shape.probed_side, entry.row);
            if candidate_holds(shape, rest_checks, kind_match, *cur, eval)?
                == ConjunctVerdict::Holds
            {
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
        if candidate_holds(shape, rest_checks, kind_match, *cur, eval)? == ConjunctVerdict::Holds {
            best = Some(entry.row);
        }
    }
    Ok(best)
}

/// Probe `index` for every surviving `kept_row`, emitting matching row pairs via `emit`.
fn probe_band_rows<C, E>(
    select: &Selection,
    plan: &BandPlan<'_>,
    rest_checks: &[FlatCheck<'_, C>],
    index: &BandIndex,
    kept_rows: &[RowNumber],
    eval: &mut E,
    emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
) -> Result<(), OperatorFault>
where
    C: ryo_table::ColumnRead,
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
                    rest_checks,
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
                    if candidate_holds(shape, rest_checks, bounds.kind_match, cur, eval)?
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
    emit_reordered_pairs(matched_pairs, eval, emit)
}

/// Emit buffered pairs restored into `(lhs, rhs)` encounter order.
fn emit_reordered_pairs<E>(
    mut matched_pairs: Vec<MatchedPair>,
    eval: &mut E,
    emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
) -> Result<(), OperatorFault> {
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
    target: BandPairTarget<'_>,
    inputs: &[S],
    ctx: PairContext<'_, S::Cursor<'_>>,
    eval: &mut E,
    emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
) -> Result<BandHandled, OperatorFault>
where
    S: TableRead,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    let BandPairTarget {
        select,
        probe: args_probe,
        plan: cached_plan,
    } = target;
    let [lhs, rhs] = inputs else {
        return Ok(BandHandled::Fallback);
    };
    if cached_plan.is_some_and(|plan| plan.has_band_ineq == ryo_tree::Presence::Absent) {
        return Ok(BandHandled::Fallback);
    }
    let sources = PairSources { lhs, rhs };
    let Some(plan) = select_band_plan(select, args_probe, &sources, ctx.phase) else {
        return Ok(BandHandled::Fallback);
    };
    if usize::from(lhs.rows()) == 0 || usize::from(rhs.rows()) == 0 {
        return Ok(BandHandled::Handled);
    }
    if all_hold(&plan.shape.constants, &[RowNumber::from(0); 2], eval)? != ConjunctVerdict::Holds {
        return Ok(BandHandled::Handled);
    }
    let (kept_source, kept_bucket) = match plan.shape.kept_side {
        BandSide::Left => (lhs, ctx.bucketed[0]),
        BandSide::Right => (rhs, ctx.bucketed[1]),
    };
    let (probed_source, probed_bucket) = match plan.shape.probed_side {
        BandSide::Left => (lhs, ctx.bucketed[0]),
        BandSide::Right => (rhs, ctx.bucketed[1]),
    };
    let kept_filters = strip_bucketed(&plan.shape.kept_filters, plan.shape.kept_side, kept_bucket);
    let kept_rows = collect_filtered_rows(
        kept_source,
        plan.shape.kept_side,
        SideFilter::Raw(&kept_filters),
        ctx,
        eval,
    )?;
    if kept_rows.is_empty() {
        return Ok(BandHandled::Handled);
    }
    let probed_filters = strip_bucketed(
        &plan.shape.probed_filters,
        plan.shape.probed_side,
        probed_bucket,
    );
    let probed_rows = collect_filtered_rows(
        probed_source,
        plan.shape.probed_side,
        SideFilter::Raw(&probed_filters),
        ctx,
        eval,
    )?;
    if probed_rows.is_empty() {
        return Ok(BandHandled::Handled);
    }
    let index = build_band_index(probed_source, &probed_rows, &plan.shape);
    if index.layout.is_empty() {
        return Ok(BandHandled::Handled);
    }
    let rest_checks = compile_checks(&plan.shape.rest, ctx.columns);
    probe_band_rows(select, &plan, &rest_checks, &index, &kept_rows, eval, emit)?;
    Ok(BandHandled::Handled)
}

/// Packed 64-bit occupancy word inside a [`RowBitmap`].
#[derive(Clone, Copy, Default)]
struct BitmapWord(u64);

/// Whether a partner row is marked present in a [`RowBitmap`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum RowPresence {
    /// Row passed pre-filtering.
    Present,
    /// Row was rejected by pre-filtering.
    Absent,
}

/// Compact 1-bit row-membership bitmap built from pre-filtered partner rows.
struct RowBitmap {
    /// Packed 64-bit occupancy words indexed by `row / 64`.
    words: Vec<BitmapWord>,
}

/// Build a [`RowBitmap`] covering `rows` within a table of `total_rows`.
fn build_row_bitmap(total_rows: Count, rows: &[RowNumber]) -> RowBitmap {
    let mut words = vec![BitmapWord(0); usize::from(total_rows).div_ceil(64)];
    for &row in rows {
        let idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
        if let Some(word) = words.get_mut(idx / 64) {
            word.0 |= 1_u64 << (idx % 64);
        }
    }
    RowBitmap { words }
}

/// Test whether `row` is marked present in `bitmap`.
#[inline]
fn bitmap_contains(bitmap: &RowBitmap, row: RowNumber) -> RowPresence {
    let idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
    if bitmap
        .words
        .get(idx / 64)
        .is_some_and(|word| (word.0 & (1_u64 << (idx % 64))) != 0)
    {
        RowPresence::Present
    } else {
        RowPresence::Absent
    }
}

/// One entry in a compact local partner hash index, sorted by `(key, row)`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct LocalEntry {
    /// Single column word or composite key hash.
    key: BandKey,
    /// Partner row number in ascending encounter order.
    row: RowNumber,
}

/// Compact sorted/hashed local lookup built over selective or multi-key partner rows.
struct LocalHashIndex {
    /// Partner rows grouped by `key` in ascending `RowNumber` order.
    rows: Vec<RowNumber>,
    /// Contiguous slice ranges inside `rows` per `BandKey`.
    runs: FxHashMap<BandKey, RunRange>,
}

/// Hash one or more column cursors at `row` into a [`BandKey`], returning `None` if any word is absent.
#[inline]
fn hash_columns<C>(cols: &[&C], row: RowNumber) -> Option<BandKey>
where
    C: ryo_table::ColumnRead,
{
    match cols {
        [] => None,
        [only] => {
            let word = u64::from(only.at(row));
            (word != u64::MAX).then_some(BandKey(word))
        }
        many => {
            let mut hasher = rustc_hash::FxHasher::default();
            for col in many {
                let word = u64::from(col.at(row));
                if word == u64::MAX {
                    return None;
                }
                hasher.write_u64(word);
            }
            Some(BandKey(hasher.finish()))
        }
    }
}

/// Build a [`LocalHashIndex`] over `partner_rows` keyed by `partner_cols`.
fn build_local_index<C>(partner_cols: &[&C], partner_rows: &[RowNumber]) -> LocalHashIndex
where
    C: ryo_table::ColumnRead,
{
    let mut entries = Vec::with_capacity(partner_rows.len());
    for &row in partner_rows {
        if let Some(key) = hash_columns(partner_cols, row) {
            entries.push(LocalEntry { key, row });
        }
    }
    entries.sort_unstable();
    let mut rows = Vec::with_capacity(entries.len());
    let mut runs = FxHashMap::default();
    let mut start = 0_usize;
    while let Some(first) = entries.get(start) {
        let key = first.key;
        let mut end = start + 1;
        while entries.get(end).is_some_and(|next| next.key == key) {
            end += 1;
        }
        let row_start = rows.len();
        for entry in entries.get(start..end).unwrap_or(&[]) {
            rows.push(entry.row);
        }
        let _prior = runs.insert(
            key,
            RunRange {
                start: Count::from(row_start),
                end: Count::from(rows.len()),
            },
        );
        start = end;
    }
    LocalHashIndex { rows, runs }
}

/// Whether `PartnerProbe::TableIndex` borrows postings via `rows_of` or routes pieces via `matching`/`find`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TableProbeMode {
    /// Borrow `&[RowNumber]` directly via `partner.rows_of` (zero-copy on single-file and `EveryPiece`).
    BorrowRows,
    /// Route through `partner.matching` / `partner.find` (`FilePieces` population; avoids materialization).
    MatchPieces,
}

/// Whether a driver row in a `StopOnFirst` scan-partner join has already found its first match.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DriverMatch {
    /// No partner row has matched this driver row yet.
    Unmatched,
    /// Earliest matching partner row has already been recorded.
    Matched,
}

/// Matched `(driver, left, right)` tuple buffered during `StopOnFirst` scan-partner execution.
#[derive(Clone, Copy)]
struct MatchedSemiPair {
    /// Driving row number used to restore exact ascending driver order.
    driver: RowNumber,
    /// Left source row number.
    left: RowNumber,
    /// Right source row number.
    right: RowNumber,
}

/// Whether a partner-side streaming scan should continue or stop early (`remaining == 0`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum ScanStep {
    /// Keep scanning remaining partner rows.
    Continue,
    /// All surviving driver rows have been matched (`StopOnFirst` early exit).
    Done,
}

/// Partner lookup strategy selected for one equijoin execution.
enum PartnerProbe<'a, S, C> {
    /// Linearly scan a tiny partner table without building a postings or hash index.
    LinearScan {
        /// Partner join column cursor.
        partner_key: C,
        /// Total row count in `partner` (when `filtered` is `None`).
        partner_len: ryo_table::RowCount,
        /// Optional pre-filtered partner row ordinals.
        filtered: Option<Vec<RowNumber>>,
    },
    /// Probe `partner.rows_of` (or `matching`/`find` for `FilePieces`) with optional row bitmap.
    TableIndex {
        /// Partner table reader.
        partner: &'a S,
        /// Partner join column.
        partner_col: ColumnNumber,
        /// Optional pre-filtered partner row bitmap (eliding `partner_checks`).
        bitmap: Option<RowBitmap>,
        /// Borrow `rows_of` vs piece-routed `matching`/`find`.
        mode: TableProbeMode,
    },
    /// Probe a local single-column or composite hash index built over filtered partner rows.
    LocalIndex {
        /// Driver-side cursors hashed in the same order as the partner index.
        driver_cols: Vec<&'a C>,
        /// Compact local partner index.
        index: LocalHashIndex,
    },
    /// Build a tiny `LocalHashIndex` on the smaller driver side and stream-scan the large `EveryPiece` partner.
    ScanPartner {
        /// Partner table reader streamed sequentially in ascending `RowNumber` order.
        partner: &'a S,
        /// Driver-side cursors hashed to build the small local index.
        driver_cols: Vec<&'a C>,
        /// Partner-side cursors hashed per streamed partner row.
        partner_cols: Vec<&'a C>,
        /// Optional pre-filtered partner row ordinals (in ascending order).
        filtered: Option<Vec<RowNumber>>,
    },
}

/// Bundled state for driving a pushed equijoin in either forward or reversed direction.
struct EquijoinPlan<'a, S, C> {
    /// Driving side.
    driver_side: BandSide,
    /// Partner side.
    partner_side: BandSide,
    /// Driving table reader.
    driver: &'a S,
    /// Single-column driving key cursor (used for `PartnerProbe::TableIndex`).
    driving_col: ColumnNumber,
    /// Compiled single-source checks on `driver` (empty when already prefiltered).
    driver_checks: FlatChecks<'a, C>,
    /// Compiled single-source checks on `partner` (empty when satisfied by bitmap or local index).
    partner_checks: FlatChecks<'a, C>,
    /// Compiled residual cross-source checks after stripping exact matched join equalities.
    cross_checks: FlatChecks<'a, C>,
    /// Pre-filtered driver rows when an indexable single-source predicate was available.
    driver_prefiltered: Option<Vec<RowNumber>>,
    /// Chosen partner lookup strategy.
    probe: PartnerProbe<'a, S, C>,
    /// Semi-join stop policy.
    stop: ProbeStop,
    /// Output ordering policy.
    order: OutputOrder,
}

/// Resolve a slice of column cursors for `side` from `columns`.
fn side_cursors<'a, C>(
    columns: &'a [&'a [C]],
    side: BandSide,
    cols: &[ColumnNumber],
) -> Option<Vec<&'a C>> {
    let table = columns.get(usize::from(side_ordinal(side)))?;
    let mut out = Vec::with_capacity(cols.len());
    for &col in cols {
        let Ok(idx) = usize::try_from(u32::from(col)) else {
            return None;
        };
        out.push(table.get(idx)?);
    }
    Some(out)
}

/// Whether the chosen partner probe guarantees exact primary-key equality without hash collisions.
#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyMatchKind {
    /// Primary single-column join equality is collision-free and may be stripped from `cross`.
    ExactSingle,
    /// Composite hash lookup requires retaining join equalities in `cross` for exact verification.
    HashedComposite,
}

/// Partner probe strategy paired with residual partner checks and key-match exactness.
struct ChosenPartner<'a, S, C> {
    /// Selected partner probe strategy.
    probe: PartnerProbe<'a, S, C>,
    /// Compiled partner checks not yet enforced by `probe`.
    checks: FlatChecks<'a, C>,
    /// Whether the primary join equality can be stripped from `cross`.
    key_match: KeyMatchKind,
}

/// Inputs to [`choose_partner_probe`] describing the oriented driver/partner sides.
struct PartnerChoiceInput<'a, 'b, S> {
    /// Join direction (`Forward` or `Reversed`).
    direction: PairDirection,
    /// Driving side.
    driver_side: BandSide,
    /// Partner side.
    partner_side: BandSide,
    /// Partner table reader.
    partner: &'a S,
    /// Primary driving join column.
    driving_col: ColumnNumber,
    /// Primary partner join column.
    partner_col: ColumnNumber,
    /// Partner single-source filter specification (raw or precompiled).
    partner_filter: SideFilter<'a, 'b>,
    /// Pre-filtered partner rows if an indexed single-source predicate was available.
    partner_prefiltered: Option<Vec<RowNumber>>,
    /// Estimated surviving driver row count.
    driver_est: Count,
    /// Distinct non-`File` cross equalities available for composite local indexing.
    non_file_pairs: &'b [CachedCrossEq],
    /// Single-file vs cross-file execution phase.
    phase: PairPhase,
    /// Piece-routing reach for `partner` on `partner_col`.
    partner_reach: KeyReach,
    /// Whether `partner` is single-use or potentially shared across consumers.
    partner_sharing: SourceSharing,
}

/// Oriented join key column lists for driver and partner sides.
struct OrientedKeyColumns {
    /// Join key columns on the driving side.
    driver: Vec<ColumnNumber>,
    /// Matching join key columns on the partner side.
    partner: Vec<ColumnNumber>,
}

/// Build column pairs in `(driver, partner)` orientation from `non_file_pairs`.
fn oriented_pairs(direction: PairDirection, pairs: &[CachedCrossEq]) -> OrientedKeyColumns {
    let (driver, partner) = pairs
        .iter()
        .map(|eq| match direction {
            PairDirection::Forward => (eq.left, eq.right),
            PairDirection::Reversed => (eq.right, eq.left),
        })
        .unzip();
    OrientedKeyColumns { driver, partner }
}

/// Whether sampling a partner table's primary equijoin column reveals skewed high-fanout buckets.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BucketSkew {
    /// Sampled buckets are small; cached single-column `TableIndex` probing is selective.
    Selective,
    /// At least one sampled bucket exceeds the fanout threshold; composite hashing avoids blowup.
    Skewed,
}

/// Sample up to 8 evenly spaced rows of `partner` on `partner_col` to detect skewed buckets.
fn partner_bucket_skew<S>(
    partner: &S,
    partner_col: ColumnNumber,
    partner_total: ryo_table::RowCount,
) -> BucketSkew
where
    S: TableRead,
{
    const SAMPLE_COUNT: usize = 8;
    const SKEW_BUCKET_THRESHOLD: usize = 64;
    let total = usize::from(partner_total);
    let cursor = partner.column(partner_col);
    let step = (total / SAMPLE_COUNT).max(1);
    for sample in 0..SAMPLE_COUNT {
        let idx = sample.saturating_mul(step);
        if idx >= total {
            break;
        }
        let Ok(row_u32) = u32::try_from(idx) else {
            break;
        };
        let key = cursor.at(RowNumber::from(row_u32));
        if key == CellWord::from(u64::MAX) {
            continue;
        }
        let mut visits = 0_usize;
        let _hit = partner.find(partner_col, key, |_| {
            visits += 1;
            if visits > SKEW_BUCKET_THRESHOLD {
                RowHit::Hit
            } else {
                RowHit::Miss
            }
        });
        if visits > SKEW_BUCKET_THRESHOLD {
            return BucketSkew::Skewed;
        }
    }
    BucketSkew::Selective
}

/// Return a contiguous partner cursor when linear scanning beats building a postings index.
fn linear_partner_cursor<'c, S>(
    input: &PartnerChoiceInput<'_, '_, S>,
    columns: &[&[S::Cursor<'c>]],
    partner_count: Count,
) -> Option<S::Cursor<'c>>
where
    S: TableRead + 'c,
{
    if input.partner_reach == KeyReach::FilePieces {
        return None;
    }
    let partner_len = usize::from(partner_count);
    let driver_len = usize::from(input.driver_est);
    let within_cap = partner_len <= SMALL_PARTNER_SCAN_LIMIT
        || driver_len.saturating_mul(partner_len) <= SMALL_PAIR_PRODUCT_LIMIT
        || (input.partner_sharing == SourceSharing::SingleUse
            && driver_len <= SINGLE_USE_SMALL_DRIVER_LIMIT
            && partner_len <= SINGLE_USE_PARTNER_SCAN_LIMIT);
    if !within_cap {
        return None;
    }
    let p_cols = side_cursors(columns, input.partner_side, &[input.partner_col])?;
    let &partner_key = p_cols.first()?;
    (input.phase == PairPhase::CrossFile
        || matches!(
            partner_key.direct_slice(),
            ryo_table::DirectSlice::Contiguous(_)
        ))
    .then_some(*partner_key)
}

/// Build a `PartnerProbe::ScanPartner` choice when an asymmetric cross-file `EveryPiece` join
/// should index the smaller driver side and stream-scan `partner` sequentially instead of building
/// a whole-table `ColumnIndex` on `partner`.
fn maybe_scan_partner<'a, 'c, S>(
    input: &PartnerChoiceInput<'a, '_, S>,
    columns: &'a [&'a [S::Cursor<'c>]],
    effective_partner_len: Count,
    filtered: Option<Vec<RowNumber>>,
    checks: FlatChecks<'a, S::Cursor<'c>>,
) -> Option<ChosenPartner<'a, S, S::Cursor<'c>>>
where
    S: TableRead + 'c,
{
    let partner_len = usize::from(effective_partner_len);
    if input.phase != PairPhase::CrossFile
        || input.partner_reach != KeyReach::EveryPiece
        || partner_len < ASYMMETRIC_SCAN_MIN_PARTNER
        || usize::from(input.driver_est).saturating_mul(4) >= partner_len
    {
        return None;
    }
    let key_cols = if input.non_file_pairs.len() >= 2 {
        oriented_pairs(input.direction, input.non_file_pairs)
    } else {
        OrientedKeyColumns {
            driver: vec![input.driving_col],
            partner: vec![input.partner_col],
        }
    };
    let d_cols = side_cursors(columns, input.driver_side, &key_cols.driver)?;
    let p_cols = side_cursors(columns, input.partner_side, &key_cols.partner)?;
    let key_match = if d_cols.len() == 1 {
        KeyMatchKind::ExactSingle
    } else {
        KeyMatchKind::HashedComposite
    };
    Some(ChosenPartner {
        probe: PartnerProbe::ScanPartner {
            partner: input.partner,
            driver_cols: d_cols,
            partner_cols: p_cols,
            filtered,
        },
        checks,
        key_match,
    })
}

/// Select `TableProbeMode` for `TableIndex`: route `FilePieces` populations through `matching`/`find`.
const fn table_probe_mode(partner_reach: KeyReach) -> TableProbeMode {
    match partner_reach {
        KeyReach::FilePieces => TableProbeMode::MatchPieces,
        KeyReach::EveryPiece => TableProbeMode::BorrowRows,
    }
}

/// Choose the partner lookup strategy when `p_rows` already prefiltered the partner table.
fn choose_prefiltered_partner<'a, 'c, S>(
    input: &PartnerChoiceInput<'a, '_, S>,
    columns: &'a [&'a [S::Cursor<'c>]],
    p_rows: Vec<RowNumber>,
) -> ChosenPartner<'a, S, S::Cursor<'c>>
where
    S: TableRead + 'c,
{
    let partner_total = usize::from(input.partner.rows());
    let p_len = p_rows.len();
    if let Some(partner_key) = linear_partner_cursor::<S>(input, columns, Count::from(p_len)) {
        return ChosenPartner {
            probe: PartnerProbe::LinearScan {
                partner_key,
                partner_len: input.partner.rows(),
                filtered: Some(p_rows),
            },
            checks: FlatChecks::empty(),
            key_match: KeyMatchKind::ExactSingle,
        };
    }
    if p_len.saturating_mul(2) <= partner_total {
        let key_cols = if input.non_file_pairs.len() >= 2 {
            oriented_pairs(input.direction, input.non_file_pairs)
        } else {
            OrientedKeyColumns {
                driver: vec![input.driving_col],
                partner: vec![input.partner_col],
            }
        };
        if let (Some(d_cols), Some(p_cols)) = (
            side_cursors(columns, input.driver_side, &key_cols.driver),
            side_cursors(columns, input.partner_side, &key_cols.partner),
        ) {
            let key_match = if d_cols.len() == 1 {
                KeyMatchKind::ExactSingle
            } else {
                KeyMatchKind::HashedComposite
            };
            let index = build_local_index(&p_cols, &p_rows);
            return ChosenPartner {
                probe: PartnerProbe::LocalIndex {
                    driver_cols: d_cols,
                    index,
                },
                checks: FlatChecks::empty(),
                key_match,
            };
        }
    }
    if let Some(scan) = maybe_scan_partner(
        input,
        columns,
        Count::from(p_len),
        Some(p_rows.clone()),
        FlatChecks::empty(),
    ) {
        return scan;
    }
    let bitmap = build_row_bitmap(Count::from(partner_total), &p_rows);
    ChosenPartner {
        probe: PartnerProbe::TableIndex {
            partner: input.partner,
            partner_col: input.partner_col,
            bitmap: Some(bitmap),
            mode: table_probe_mode(input.partner_reach),
        },
        checks: FlatChecks::empty(),
        key_match: KeyMatchKind::ExactSingle,
    }
}

/// Select the partner lookup strategy (`LinearScan`, `LocalIndex`, `TableIndex` with bitmap, or plain `TableIndex`).
fn choose_partner_probe<'a, 'c, S, E>(
    input: PartnerChoiceInput<'a, '_, S>,
    columns: &'a [&'a [S::Cursor<'c>]],
    eval: &mut E,
) -> Result<Option<ChosenPartner<'a, S, S::Cursor<'c>>>, OperatorFault>
where
    S: TableRead + 'c,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    let partner_total = usize::from(input.partner.rows());
    let driver_est = usize::from(input.driver_est);
    if driver_est == 0 || partner_total == 0 {
        return Ok(None);
    }
    if let Some(p_rows) = input.partner_prefiltered {
        let meta = PartnerChoiceInput {
            partner_prefiltered: None,
            ..input
        };
        return Ok(Some(choose_prefiltered_partner(&meta, columns, p_rows)));
    }
    if let Some(partner_key) =
        linear_partner_cursor::<S>(&input, columns, Count::from(partner_total))
    {
        return Ok(Some(ChosenPartner {
            probe: PartnerProbe::LinearScan {
                partner_key,
                partner_len: input.partner.rows(),
                filtered: None,
            },
            checks: bind_side_filter(input.partner_filter, None, columns),
            key_match: KeyMatchKind::ExactSingle,
        }));
    }
    if let Some(scan) = maybe_scan_partner(
        &input,
        columns,
        Count::from(partner_total),
        None,
        bind_side_filter(input.partner_filter, None, columns),
    ) {
        return Ok(Some(scan));
    }
    let has_high_card_key = input
        .non_file_pairs
        .iter()
        .any(|eq| matches!(eq.kind, CellKind::Node | CellKind::Span));
    let composite_worthwhile = !has_high_card_key
        || (partner_total >= 1_024
            && usize::from(input.driver_est) >= 512
            && partner_bucket_skew(input.partner, input.partner_col, input.partner.rows())
                == BucketSkew::Skewed);
    if input.non_file_pairs.len() >= 2
        && composite_worthwhile
        && partner_total > 0
        && usize::from(input.driver_est).saturating_mul(4) >= partner_total
    {
        let p_rows = collect_filtered_rows(
            input.partner,
            input.partner_side,
            input.partner_filter,
            PairContext {
                columns,
                bucketed: [None, None],
                phase: input.phase,
                reaches: [input.partner_reach; 2],
                sharing: [input.partner_sharing; 2],
            },
            eval,
        )?;
        if p_rows.is_empty() {
            return Ok(None);
        }
        let key_cols = oriented_pairs(input.direction, input.non_file_pairs);
        if let (Some(d_cols), Some(p_cols)) = (
            side_cursors(columns, input.driver_side, &key_cols.driver),
            side_cursors(columns, input.partner_side, &key_cols.partner),
        ) {
            let index = build_local_index(&p_cols, &p_rows);
            return Ok(Some(ChosenPartner {
                probe: PartnerProbe::LocalIndex {
                    driver_cols: d_cols,
                    index,
                },
                checks: FlatChecks::empty(),
                key_match: KeyMatchKind::HashedComposite,
            }));
        }
    }
    Ok(Some(ChosenPartner {
        probe: PartnerProbe::TableIndex {
            partner: input.partner,
            partner_col: input.partner_col,
            bitmap: None,
            mode: table_probe_mode(input.partner_reach),
        },
        checks: bind_side_filter(input.partner_filter, None, columns),
        key_match: KeyMatchKind::ExactSingle,
    }))
}

/// Pre-filtered side estimates and direction prior to equijoin driving.
struct PreparedSides {
    /// Pre-filtered left rows when an indexed single-source predicate existed.
    left_indexed: Option<Vec<RowNumber>>,
    /// Pre-filtered right rows when an indexed single-source predicate existed.
    right_indexed: Option<Vec<RowNumber>>,
    /// Chosen driving direction.
    direction: PairDirection,
    /// Semi-join stop policy.
    stop: ProbeStop,
}

/// Pre-filter whichever sides carry an indexable single-source predicate and choose join direction.
fn prepare_equijoin_sides<S, E>(
    left_filter: SideFilter<'_, '_>,
    right_filter: SideFilter<'_, '_>,
    stop_on_first: Option<PairDirection>,
    sources: &PairSources<'_, S>,
    ctx: PairContext<'_, S::Cursor<'_>>,
    eval: &mut E,
) -> Result<Option<PreparedSides>, OperatorFault>
where
    S: TableRead,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    let PairSources { lhs, rhs } = *sources;
    let (lhs_rows, rhs_rows) = (usize::from(lhs.rows()), usize::from(rhs.rows()));
    let eager_left = side_filter_activity(left_filter) == FilterActivity::Active
        && lhs_rows > SMALL_FILTER_SCAN_LIMIT
        && (ctx.sharing[0] == SourceSharing::Shared
            || lhs_rows <= 4_096
            || lhs_rows <= rhs_rows.saturating_mul(4))
        && side_filter_candidate(left_filter, BandSide::Left).is_some();
    let left_indexed = if eager_left {
        let rows = collect_filtered_rows(lhs, BandSide::Left, left_filter, ctx, eval)?;
        if rows.is_empty() {
            return Ok(None);
        }
        Some(rows)
    } else {
        None
    };
    let eager_right = side_filter_activity(right_filter) == FilterActivity::Active
        && rhs_rows > SMALL_FILTER_SCAN_LIMIT
        && (ctx.sharing[1] == SourceSharing::Shared
            || rhs_rows <= 4_096
            || rhs_rows <= lhs_rows.saturating_mul(4))
        && side_filter_candidate(right_filter, BandSide::Right).is_some();
    let right_indexed = if eager_right {
        let rows = collect_filtered_rows(rhs, BandSide::Right, right_filter, ctx, eval)?;
        if rows.is_empty() {
            return Ok(None);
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
    Ok(Some(PreparedSides {
        left_indexed,
        right_indexed,
        direction,
        stop,
    }))
}

/// Collect distinct non-`File` cross-source equality column pairs from `cross`.
fn non_file_equalities(cross: &[&Scalar]) -> Vec<CachedCrossEq> {
    let mut pairs = Vec::new();
    for &conj in cross {
        if let Some(eq) = cross_equality_spec(conj)
            && eq.kind != CellKind::File
            && !pairs
                .iter()
                .any(|prior: &CachedCrossEq| prior.left == eq.left && prior.right == eq.right)
        {
            pairs.push(eq);
        }
    }
    pairs
}

/// Strip the exact primary join equality (and redundant `File` equalities in `SingleFileClean`)
/// from `cross`.
fn residual_cross_preds<'a>(
    cross: &[&'a Scalar],
    keys: EquijoinKeys,
    key_match: KeyMatchKind,
    phase: PairPhase,
) -> Vec<&'a Scalar> {
    let elide_file = phase == PairPhase::SingleFileClean;
    cross
        .iter()
        .copied()
        .filter(|conj| {
            !cross_equality_spec(conj).is_some_and(|eq| {
                (key_match == KeyMatchKind::ExactSingle
                    && eq.left == keys.left
                    && eq.right == keys.right)
                    || (elide_file && eq.kind == CellKind::File)
            })
        })
        .collect()
}

/// Bundled side/cross filters and equijoin key metadata for [`run_equijoin_pushed`].
#[derive(Clone, Copy)]
struct EquijoinSpec<'a, 'b> {
    /// Left single-source filter specification.
    left: SideFilter<'a, 'b>,
    /// Right single-source filter specification.
    right: SideFilter<'a, 'b>,
    /// Residual cross-source filter specification.
    cross: CrossFilter<'a, 'b>,
    /// Distinct non-`File` cross equalities for composite local indexing.
    non_file_pairs: &'b [CachedCrossEq],
    /// Primary equijoin key columns.
    keys: EquijoinKeys,
    /// Optional semi-join direction.
    stop_on_first: Option<PairDirection>,
}

/// Oriented driver and partner bindings for one equijoin execution.
struct OrientedEquijoin<'a, 'b, S> {
    /// Join direction (`Forward` or `Reversed`).
    direction: PairDirection,
    /// Semi-join stop policy.
    stop: ProbeStop,
    /// Driving side.
    driver_side: BandSide,
    /// Partner side.
    partner_side: BandSide,
    /// Driving table reader.
    driver: &'a S,
    /// Partner table reader.
    partner: &'a S,
    /// Driving join column.
    driving_col: ColumnNumber,
    /// Partner join column.
    partner_col: ColumnNumber,
    /// Driving single-source filter.
    driver_filter: SideFilter<'a, 'b>,
    /// Partner single-source filter.
    partner_filter: SideFilter<'a, 'b>,
    /// Pre-filtered driver rows, if any.
    driver_prefiltered: Option<Vec<RowNumber>>,
    /// Pre-filtered partner rows, if any.
    partner_prefiltered: Option<Vec<RowNumber>>,
    /// Output ordering policy.
    order: OutputOrder,
}

/// Orient equijoin driver and partner bindings according to `sides.direction`.
fn orient_equijoin<'a, 'b, S>(
    spec: EquijoinSpec<'a, 'b>,
    sides: PreparedSides,
    sources: &PairSources<'a, S>,
) -> OrientedEquijoin<'a, 'b, S> {
    let PairSources { lhs, rhs } = *sources;
    match sides.direction {
        PairDirection::Forward => OrientedEquijoin {
            direction: sides.direction,
            stop: sides.stop,
            driver_side: BandSide::Left,
            partner_side: BandSide::Right,
            driver: lhs,
            partner: rhs,
            driving_col: spec.keys.left,
            partner_col: spec.keys.right,
            driver_filter: spec.left,
            partner_filter: spec.right,
            driver_prefiltered: sides.left_indexed,
            partner_prefiltered: sides.right_indexed,
            order: OutputOrder::Direct,
        },
        PairDirection::Reversed => OrientedEquijoin {
            direction: sides.direction,
            stop: sides.stop,
            driver_side: BandSide::Right,
            partner_side: BandSide::Left,
            driver: rhs,
            partner: lhs,
            driving_col: spec.keys.right,
            partner_col: spec.keys.left,
            driver_filter: spec.right,
            partner_filter: spec.left,
            driver_prefiltered: sides.right_indexed,
            partner_prefiltered: sides.left_indexed,
            order: if sides.stop == ProbeStop::Exhaustive {
                OutputOrder::ReorderByLeft
            } else {
                OutputOrder::Direct
            },
        },
    }
}

/// Run a two-source equijoin with filter pushdown, smaller-side driving, partner reuse,
/// and composite local indexing when beneficial.
fn run_equijoin_pushed<S, E>(
    spec: EquijoinSpec<'_, '_>,
    sources: &PairSources<'_, S>,
    ctx: PairContext<'_, S::Cursor<'_>>,
    eval: &mut E,
    emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
) -> Result<(), OperatorFault>
where
    S: TableRead,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    let Some(sides) = prepare_equijoin_sides(
        spec.left,
        spec.right,
        spec.stop_on_first,
        sources,
        ctx,
        eval,
    )?
    else {
        return Ok(());
    };
    let oriented = orient_equijoin(spec, sides, sources);
    let direction = oriented.direction;
    let stop = oriented.stop;
    let driver_est = oriented
        .driver_prefiltered
        .as_ref()
        .map_or_else(|| usize::from(oriented.driver.rows()), Vec::len);
    let driver_checks = if oriented.driver_prefiltered.is_some() {
        FlatChecks::empty()
    } else {
        bind_side_filter(oriented.driver_filter, None, ctx.columns)
    };
    let (partner_reach, partner_sharing) = match oriented.partner_side {
        BandSide::Left => (ctx.reaches[0], ctx.sharing[0]),
        BandSide::Right => (ctx.reaches[1], ctx.sharing[1]),
    };
    let Some(chosen) = choose_partner_probe(
        PartnerChoiceInput {
            direction,
            driver_side: oriented.driver_side,
            partner_side: oriented.partner_side,
            partner: oriented.partner,
            driving_col: oriented.driving_col,
            partner_col: oriented.partner_col,
            partner_filter: oriented.partner_filter,
            partner_prefiltered: oriented.partner_prefiltered,
            driver_est: Count::from(driver_est),
            non_file_pairs: spec.non_file_pairs,
            phase: ctx.phase,
            partner_reach,
            partner_sharing,
        },
        ctx.columns,
        eval,
    )?
    else {
        return Ok(());
    };
    let cross_checks = bind_cross_filter(
        spec.cross,
        Some(spec.keys),
        chosen.key_match,
        ctx.phase,
        ctx.columns,
    );
    let plan = EquijoinPlan {
        driver_side: oriented.driver_side,
        partner_side: oriented.partner_side,
        driver: oriented.driver,
        driving_col: oriented.driving_col,
        driver_checks,
        partner_checks: chosen.checks,
        cross_checks,
        driver_prefiltered: oriented.driver_prefiltered,
        probe: chosen.probe,
        stop,
        order: oriented.order,
    };
    execute_equijoin_plan(plan, eval, emit)
}

/// Whether a linear partner probe should continue scanning or stop after its first match.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PartnerStep {
    /// Keep scanning remaining partner rows.
    Continue,
    /// Stop scanning after the first matched partner row (`StopOnFirst`).
    Stop,
}

/// Scan a tiny contiguous partner column linearly against `key`, invoking `try_partner` on hits.
fn scan_linear_partner<C, E>(
    partner_key: C,
    partner_len: ryo_table::RowCount,
    filtered: Option<&[RowNumber]>,
    key: CellWord,
    eval: &mut E,
    mut try_partner: impl FnMut(RowNumber, &mut E) -> Result<PartnerStep, OperatorFault>,
) -> Result<(), OperatorFault>
where
    C: ryo_table::ColumnRead,
{
    if let Some(p_slice) = filtered {
        for &p_row in p_slice {
            if partner_key.at(p_row) == key && try_partner(p_row, eval)? == PartnerStep::Stop {
                break;
            }
        }
    } else if let ryo_table::DirectSlice::Contiguous(slice) = partner_key.direct_slice() {
        let limit = usize::from(partner_len);
        for (idx, &word) in slice.iter().take(limit).enumerate() {
            if word == key {
                let p_row = RowNumber::from(
                    u32::try_from(idx).map_err(|_ovf| OperatorFault::ShapeMismatch)?,
                );
                if try_partner(p_row, eval)? == PartnerStep::Stop {
                    break;
                }
            }
        }
    } else {
        for p_row in row_numbers(partner_len)? {
            if partner_key.at(p_row) == key && try_partner(p_row, eval)? == PartnerStep::Stop {
                break;
            }
        }
    }
    Ok(())
}

/// Evaluate partner/cross checks and emit (or buffer) one matched `(driver, partner)` pair.
fn accept_partner_row<S, E>(
    plan: &EquijoinPlan<'_, S, S::Cursor<'_>>,
    cur: &mut [RowNumber; 2],
    p_row: RowNumber,
    eval: &mut E,
    matched_pairs: &mut Vec<MatchedPair>,
    emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
) -> Result<PartnerStep, OperatorFault>
where
    S: TableRead,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    set_side(cur, plan.partner_side, p_row);
    if (plan.partner_checks.state() == ryo_tree::Presence::Present
        && eval_checks(plan.partner_checks.as_slice(), cur, eval)? != FlatVerdict::Holds)
        || (plan.cross_checks.state() == ryo_tree::Presence::Present
            && eval_checks(plan.cross_checks.as_slice(), cur, eval)? != FlatVerdict::Holds)
    {
        return Ok(PartnerStep::Continue);
    }
    match plan.order {
        OutputOrder::ReorderByLeft => matched_pairs.push(MatchedPair {
            left: cur[0],
            right: cur[1],
        }),
        OutputOrder::Direct => emit(*cur, eval)?,
    }
    Ok(if plan.stop == ProbeStop::StopOnFirst {
        PartnerStep::Stop
    } else {
        PartnerStep::Continue
    })
}

/// Collect surviving driver rows in ascending order after applying `driver_checks` if needed.
fn collect_driver_rows<S, E>(
    driver: &S,
    driver_side: BandSide,
    driver_prefiltered: Option<Vec<RowNumber>>,
    driver_checks: &[FlatCheck<'_, S::Cursor<'_>>],
    eval: &mut E,
) -> Result<Vec<RowNumber>, OperatorFault>
where
    S: TableRead,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    if let Some(filtered) = driver_prefiltered {
        return Ok(filtered);
    }
    if driver_checks.is_empty() {
        return Ok(row_numbers(driver.rows())?.collect());
    }
    let mut cur = [RowNumber::from(0); 2];
    let mut kept = Vec::new();
    for d_row in row_numbers(driver.rows())? {
        set_side(&mut cur, driver_side, d_row);
        if eval_checks(driver_checks, &cur, eval)? == FlatVerdict::Holds {
            kept.push(d_row);
        }
    }
    Ok(kept)
}

/// Mutable buffers accumulated while streaming `partner` against a small `driver_index`.
struct ScanPartnerState {
    /// Per-driver-entry match flags used for `StopOnFirst` deduplication and early exit.
    matched: Vec<DriverMatch>,
    /// Count of surviving driver entries not yet matched (`StopOnFirst`).
    remaining: Count,
    /// Matched `(left, right)` pairs buffered for `(left, right)` sorting (`Exhaustive`).
    matched_pairs: Vec<MatchedPair>,
    /// Earliest matching partner pair per driver row (`StopOnFirst`).
    semi_pairs: Vec<MatchedSemiPair>,
    /// Reusable active row pair `[left, right]`.
    cur: [RowNumber; 2],
}

/// Probe `driver_index` for one streamed `partner` row `p_row` and record accepted matches.
fn probe_streamed_partner_row<S, E>(
    plan: &EquijoinPlan<'_, S, S::Cursor<'_>>,
    driver_index: &LocalHashIndex,
    partner_cols: &[&S::Cursor<'_>],
    p_row: RowNumber,
    state: &mut ScanPartnerState,
    eval: &mut E,
) -> Result<ScanStep, OperatorFault>
where
    S: TableRead,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    let Some(key) = hash_columns(partner_cols, p_row) else {
        return Ok(ScanStep::Continue);
    };
    let Some(range) = driver_index.runs.get(&key) else {
        return Ok(ScanStep::Continue);
    };
    set_side(&mut state.cur, plan.partner_side, p_row);
    if plan.partner_checks.state() == ryo_tree::Presence::Present
        && eval_checks(plan.partner_checks.as_slice(), &state.cur, eval)? != FlatVerdict::Holds
    {
        return Ok(ScanStep::Continue);
    }
    let start = usize::from(range.start);
    let end = usize::from(range.end);
    for pos in start..end {
        if plan.stop == ProbeStop::StopOnFirst
            && state.matched.get(pos) == Some(&DriverMatch::Matched)
        {
            continue;
        }
        let Some(&d_row) = driver_index.rows.get(pos) else {
            continue;
        };
        set_side(&mut state.cur, plan.driver_side, d_row);
        if plan.cross_checks.state() == ryo_tree::Presence::Present
            && eval_checks(plan.cross_checks.as_slice(), &state.cur, eval)? != FlatVerdict::Holds
        {
            continue;
        }
        match plan.stop {
            ProbeStop::Exhaustive => {
                state.matched_pairs.push(MatchedPair {
                    left: state.cur[0],
                    right: state.cur[1],
                });
            }
            ProbeStop::StopOnFirst => {
                if let Some(slot) = state.matched.get_mut(pos) {
                    *slot = DriverMatch::Matched;
                }
                state.semi_pairs.push(MatchedSemiPair {
                    driver: d_row,
                    left: state.cur[0],
                    right: state.cur[1],
                });
                let left = usize::from(state.remaining).saturating_sub(1);
                state.remaining = Count::from(left);
                if left == 0 {
                    return Ok(ScanStep::Done);
                }
            }
        }
    }
    Ok(ScanStep::Continue)
}

/// Build a tiny `LocalHashIndex` on the surviving driver rows and stream-scan `partner` in
/// ascending `RowNumber` order, preserving exact `Exhaustive` `(left, right)` and `StopOnFirst`
/// ascending-driver + earliest-partner semantics while skipping `NULL` keys.
fn execute_scan_partner<S, E>(
    mut plan: EquijoinPlan<'_, S, S::Cursor<'_>>,
    partner: &S,
    driver_cols: &[&S::Cursor<'_>],
    partner_cols: &[&S::Cursor<'_>],
    partner_filtered: Option<Vec<RowNumber>>,
    eval: &mut E,
    emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
) -> Result<(), OperatorFault>
where
    S: TableRead,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    let kept_rows = collect_driver_rows(
        plan.driver,
        plan.driver_side,
        plan.driver_prefiltered.take(),
        plan.driver_checks.as_slice(),
        eval,
    )?;
    if kept_rows.is_empty() {
        return Ok(());
    }
    let driver_index = build_local_index(driver_cols, &kept_rows);
    if driver_index.rows.is_empty() {
        return Ok(());
    }
    let mut state = ScanPartnerState {
        matched: if plan.stop == ProbeStop::StopOnFirst {
            vec![DriverMatch::Unmatched; driver_index.rows.len()]
        } else {
            Vec::new()
        },
        remaining: Count::from(driver_index.rows.len()),
        matched_pairs: Vec::new(),
        semi_pairs: Vec::new(),
        cur: [RowNumber::from(0); 2],
    };
    if let Some(p_rows) = partner_filtered {
        for p_row in p_rows {
            if probe_streamed_partner_row(
                &plan,
                &driver_index,
                partner_cols,
                p_row,
                &mut state,
                eval,
            )? == ScanStep::Done
            {
                break;
            }
        }
    } else {
        for p_row in row_numbers(partner.rows())? {
            if probe_streamed_partner_row(
                &plan,
                &driver_index,
                partner_cols,
                p_row,
                &mut state,
                eval,
            )? == ScanStep::Done
            {
                break;
            }
        }
    }
    drop(driver_index);
    if plan.stop == ProbeStop::StopOnFirst {
        state.semi_pairs.sort_unstable_by_key(|pair| pair.driver);
        for pair in state.semi_pairs {
            emit([pair.left, pair.right], eval)?;
        }
        Ok(())
    } else {
        emit_reordered_pairs(state.matched_pairs, eval, emit)
    }
}

/// Mutable output scratch shared across driver rows in [`execute_equijoin_plan`].
struct DriverRunState {
    /// Buffered pairs restored into `(lhs, rhs)` order when reversed.
    matched_pairs: Vec<MatchedPair>,
    /// Reusable active row pair `[left, right]`.
    cur: [RowNumber; 2],
}

/// Driving row paired with its non-null lookup key for `FilePieces` `find` probes.
#[derive(Clone, Copy)]
struct DriverProbeKey {
    /// Driving row number.
    row: RowNumber,
    /// Non-null join key word.
    key: CellWord,
}

/// Probe a `FilePieces` partner for the earliest matching row via `find` without filling `match_buf`.
fn emit_first_piece_match<S, E>(
    plan: &EquijoinPlan<'_, S, S::Cursor<'_>>,
    partner: &S,
    partner_col: ColumnNumber,
    driver: DriverProbeKey,
    state: &mut DriverRunState,
    eval: &mut E,
    emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
) -> Result<(), OperatorFault>
where
    S: TableRead,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    let mut first_row = None;
    let _hit = partner.find(partner_col, driver.key, |row| {
        first_row = Some(row);
        RowHit::Hit
    });
    if let Some(p_row) = first_row {
        set_side(&mut state.cur, plan.driver_side, driver.row);
        let _step = accept_partner_row(
            plan,
            &mut state.cur,
            p_row,
            eval,
            &mut state.matched_pairs,
            emit,
        )?;
    }
    Ok(())
}

/// Walk `p_rows` for one driver row, honoring `bitmap` and `StopOnFirst` short-circuiting.
fn emit_partner_slice<S, E>(
    plan: &EquijoinPlan<'_, S, S::Cursor<'_>>,
    d_row: RowNumber,
    p_rows: &[RowNumber],
    bitmap: Option<&RowBitmap>,
    state: &mut DriverRunState,
    eval: &mut E,
    emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
) -> Result<(), OperatorFault>
where
    S: TableRead,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    if p_rows.is_empty() {
        return Ok(());
    }
    set_side(&mut state.cur, plan.driver_side, d_row);
    for &p_row in p_rows {
        if let Some(mask) = bitmap
            && bitmap_contains(mask, p_row) == RowPresence::Absent
        {
            continue;
        }
        if accept_partner_row(
            plan,
            &mut state.cur,
            p_row,
            eval,
            &mut state.matched_pairs,
            emit,
        )? == PartnerStep::Stop
        {
            break;
        }
    }
    Ok(())
}

/// Driver row paired with its pre-filter status for [`visit_equijoin_driver`].
#[derive(Clone, Copy)]
struct DriverStep {
    /// Driving row number.
    row: RowNumber,
    /// Whether `plan.driver_checks` must still be evaluated on `row`.
    filter: DriverFilter,
}

/// Evaluate one driver row against `plan.probe`, emitting or buffering all accepted matches.
fn visit_equijoin_driver<S, E>(
    plan: &EquijoinPlan<'_, S, S::Cursor<'_>>,
    driving_key: S::Cursor<'_>,
    step: DriverStep,
    match_buf: &mut Vec<RowNumber>,
    state: &mut DriverRunState,
    eval: &mut E,
    emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
) -> Result<(), OperatorFault>
where
    S: TableRead,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    let d_row = step.row;
    if step.filter == DriverFilter::CheckDriver
        && plan.driver_checks.state() == ryo_tree::Presence::Present
    {
        set_side(&mut state.cur, plan.driver_side, d_row);
        if eval_checks(plan.driver_checks.as_slice(), &state.cur, eval)? != FlatVerdict::Holds {
            return Ok(());
        }
    }
    let (p_rows, bitmap) = match &plan.probe {
        PartnerProbe::LinearScan {
            partner_key,
            partner_len,
            filtered,
        } => {
            let key = driving_key.at(d_row);
            if u64::from(key) == u64::MAX {
                return Ok(());
            }
            set_side(&mut state.cur, plan.driver_side, d_row);
            return scan_linear_partner(
                *partner_key,
                *partner_len,
                filtered.as_deref(),
                key,
                eval,
                |p_row, row_eval| {
                    accept_partner_row(
                        plan,
                        &mut state.cur,
                        p_row,
                        row_eval,
                        &mut state.matched_pairs,
                        emit,
                    )
                },
            );
        }
        PartnerProbe::TableIndex {
            partner,
            partner_col,
            bitmap,
            mode,
        } => {
            let key = driving_key.at(d_row);
            if u64::from(key) == u64::MAX {
                return Ok(());
            }
            match mode {
                TableProbeMode::BorrowRows => {
                    (partner.rows_of(*partner_col, key).0, bitmap.as_ref())
                }
                TableProbeMode::MatchPieces => {
                    if plan.stop == ProbeStop::StopOnFirst
                        && bitmap.is_none()
                        && plan.partner_checks.state() == ryo_tree::Presence::Absent
                        && plan.cross_checks.state() == ryo_tree::Presence::Absent
                    {
                        return emit_first_piece_match(
                            plan,
                            *partner,
                            *partner_col,
                            DriverProbeKey { row: d_row, key },
                            state,
                            eval,
                            emit,
                        );
                    }
                    partner.matching(*partner_col, key, match_buf);
                    (match_buf.as_slice(), bitmap.as_ref())
                }
            }
        }
        PartnerProbe::LocalIndex { driver_cols, index } => {
            let Some(key) = hash_columns(driver_cols, d_row) else {
                return Ok(());
            };
            let Some(range) = index.runs.get(&key) else {
                return Ok(());
            };
            let slice = index
                .rows
                .get(usize::from(range.start)..usize::from(range.end))
                .unwrap_or(&[]);
            (slice, None)
        }
        PartnerProbe::ScanPartner { .. } => return Ok(()),
    };
    emit_partner_slice(plan, d_row, p_rows, bitmap, state, eval, emit)
}

/// Drive the chosen `EquijoinPlan` and restore `(lhs, rhs)` encounter order when reversed.
fn execute_equijoin_plan<S, E>(
    plan: EquijoinPlan<'_, S, S::Cursor<'_>>,
    eval: &mut E,
    emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
) -> Result<(), OperatorFault>
where
    S: TableRead,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    if let PartnerProbe::ScanPartner {
        partner,
        driver_cols,
        partner_cols,
        filtered,
    } = plan.probe
    {
        let scan_plan = EquijoinPlan {
            probe: PartnerProbe::TableIndex {
                partner,
                partner_col: plan.driving_col,
                bitmap: None,
                mode: TableProbeMode::BorrowRows,
            },
            ..plan
        };
        return execute_scan_partner(
            scan_plan,
            partner,
            &driver_cols,
            &partner_cols,
            filtered,
            eval,
            emit,
        );
    }
    let driver_prefiltered = plan.driver_prefiltered;
    let plan = EquijoinPlan {
        driver_prefiltered: None,
        ..plan
    };
    let driving_key = plan.driver.column(plan.driving_col);
    let mut match_buf: Vec<RowNumber> = Vec::new();
    let mut state = DriverRunState {
        matched_pairs: Vec::new(),
        cur: [RowNumber::from(0); 2],
    };
    if let Some(filtered) = driver_prefiltered {
        for d_row in filtered {
            visit_equijoin_driver(
                &plan,
                driving_key,
                DriverStep {
                    row: d_row,
                    filter: DriverFilter::AlreadyFiltered,
                },
                &mut match_buf,
                &mut state,
                eval,
                emit,
            )?;
        }
    } else {
        for d_row in row_numbers(plan.driver.rows())? {
            visit_equijoin_driver(
                &plan,
                driving_key,
                DriverStep {
                    row: d_row,
                    filter: DriverFilter::CheckDriver,
                },
                &mut match_buf,
                &mut state,
                eval,
                emit,
            )?;
        }
    }
    emit_reordered_pairs(state.matched_pairs, eval, emit)
}

/// Bundled single-source and cross-source filters for dispatching a two-source pushed select.
#[derive(Clone, Copy)]
struct PairFilters<'a, 'b> {
    /// Left single-source filter specification.
    left: SideFilter<'a, 'b>,
    /// Right single-source filter specification.
    right: SideFilter<'a, 'b>,
    /// Residual cross-source filter specification.
    cross: CrossFilter<'a, 'b>,
    /// Distinct non-`File` cross equalities for composite local indexing.
    non_file_pairs: &'b [CachedCrossEq],
    /// Whether every cross-source equality is `CellKind::File`.
    file_only_cross: FileOnlyCross,
    /// Optional semi-join direction.
    stop_on_first: Option<PairDirection>,
}

/// Run a two-source Cartesian select after pushing single-source filters onto both sides.
fn run_cartesian_pushed<S, E>(
    filters: &PairFilters<'_, '_>,
    sources: &PairSources<'_, S>,
    ctx: PairContext<'_, S::Cursor<'_>>,
    eval: &mut E,
    emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
) -> Result<(), OperatorFault>
where
    S: TableRead,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    let PairSources { lhs, rhs } = *sources;
    let left_rows = collect_filtered_rows(lhs, BandSide::Left, filters.left, ctx, eval)?;
    if left_rows.is_empty() {
        return Ok(());
    }
    let right_rows = collect_filtered_rows(rhs, BandSide::Right, filters.right, ctx, eval)?;
    if right_rows.is_empty() {
        return Ok(());
    }
    let cross_checks = bind_cross_filter(
        filters.cross,
        None,
        KeyMatchKind::HashedComposite,
        ctx.phase,
        ctx.columns,
    );
    if filters.stop_on_first == Some(PairDirection::Reversed) {
        for &r_row in &right_rows {
            for &l_row in &left_rows {
                let pair = [l_row, r_row];
                if cross_checks.state() == ryo_tree::Presence::Absent
                    || eval_checks(cross_checks.as_slice(), &pair, eval)? == FlatVerdict::Holds
                {
                    emit(pair, eval)?;
                    break;
                }
            }
        }
    } else {
        for &l_row in &left_rows {
            for &r_row in &right_rows {
                let pair = [l_row, r_row];
                if cross_checks.state() == ryo_tree::Presence::Absent
                    || eval_checks(cross_checks.as_slice(), &pair, eval)? == FlatVerdict::Holds
                {
                    emit(pair, eval)?;
                    if filters.stop_on_first.is_some() {
                        break;
                    }
                }
            }
        }
    }
    Ok(())
}

/// Dispatch an equijoin or cartesian pair select once side/cross filters are resolved.
fn dispatch_pair_pushed<S, E>(
    select: &Selection,
    filters: PairFilters<'_, '_>,
    sources: &PairSources<'_, S>,
    ctx: PairContext<'_, S::Cursor<'_>>,
    eval: &mut E,
    emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
) -> Result<(), OperatorFault>
where
    S: TableRead,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    match &select.candidates {
        Candidates::Pair {
            left: l_col,
            right: r_col,
        } => {
            let file_only_in_single_file = matches!(
                ctx.phase,
                PairPhase::SingleFile | PairPhase::SingleFileClean
            ) && filters.file_only_cross == FileOnlyCross::OnlyFile;
            if file_only_in_single_file {
                run_cartesian_pushed(&filters, sources, ctx, eval, emit)
            } else {
                run_equijoin_pushed(
                    EquijoinSpec {
                        left: filters.left,
                        right: filters.right,
                        cross: filters.cross,
                        non_file_pairs: filters.non_file_pairs,
                        keys: EquijoinKeys {
                            left: *l_col,
                            right: *r_col,
                        },
                        stop_on_first: filters.stop_on_first,
                    },
                    sources,
                    ctx,
                    eval,
                    emit,
                )
            }
        }
        Candidates::All | Candidates::Literal { .. } | Candidates::Member { .. } => {
            run_cartesian_pushed(&filters, sources, ctx, eval, emit)
        }
    }
}

/// Execute a two-source select with single-source filter pushdown, smaller-side equijoin drive,
/// and exact `(lhs, rhs)` encounter-order preservation.
pub(crate) fn run_pair_pushed<S, E>(
    target: BandPairTarget<'_>,
    lhs: &S,
    rhs: &S,
    ctx: PairContext<'_, S::Cursor<'_>>,
    eval: &mut E,
    emit: &mut impl FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault>,
) -> Result<(), OperatorFault>
where
    S: TableRead,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
{
    let BandPairTarget {
        select,
        probe: args_probe,
        plan: cached_plan,
    } = target;
    let stop_on_first = match args_probe {
        ProbeMark::Probed(index) if usize::from(*index) == 0 => Some(PairDirection::Reversed),
        ProbeMark::Probed(index) if usize::from(*index) == 1 => Some(PairDirection::Forward),
        ProbeMark::Unmarked | ProbeMark::Filtered(_) | ProbeMark::Probed(_) => None,
    };
    let sources = PairSources { lhs, rhs };
    if let Some(pair_plan) = cached_plan.and_then(|plan| plan.pair.as_deref()) {
        if !pair_plan.constants.is_empty() {
            let const_checks = bind_checks(&pair_plan.constants, &select.condition, ctx.columns);
            if eval_checks(const_checks.as_slice(), &[RowNumber::from(0); 2], eval)?
                != FlatVerdict::Holds
            {
                return Ok(());
            }
        }
        let filters = PairFilters {
            left: SideFilter::Compiled {
                specs: &pair_plan.left_checks,
                bucket: ctx.bucketed[0],
                candidate: pair_plan.left_candidate.as_ref(),
                alt_candidate: pair_plan.left_alt_candidate.as_ref(),
                root: &select.condition,
            },
            right: SideFilter::Compiled {
                specs: &pair_plan.right_checks,
                bucket: ctx.bucketed[1],
                candidate: pair_plan.right_candidate.as_ref(),
                alt_candidate: pair_plan.right_alt_candidate.as_ref(),
                root: &select.condition,
            },
            cross: CrossFilter::Compiled {
                plan: pair_plan,
                root: &select.condition,
            },
            non_file_pairs: &pair_plan.non_file_pairs,
            file_only_cross: pair_plan.file_only_cross,
            stop_on_first,
        };
        return dispatch_pair_pushed(select, filters, &sources, ctx, eval, emit);
    }
    let Some(split) = split_pair(&select.condition) else {
        return Err(OperatorFault::ShapeMismatch);
    };
    if all_hold(&split.constants, &[RowNumber::from(0); 2], eval)? != ConjunctVerdict::Holds {
        return Ok(());
    }
    let left_preds = strip_bucketed(&split.left, BandSide::Left, ctx.bucketed[0]);
    let right_preds = strip_bucketed(&split.right, BandSide::Right, ctx.bucketed[1]);
    let non_file_pairs = non_file_equalities(&split.cross);
    let file_only_cross = if split
        .cross
        .iter()
        .filter_map(|conj| cross_equality_spec(conj))
        .all(|eq| eq.kind == CellKind::File)
    {
        FileOnlyCross::OnlyFile
    } else {
        FileOnlyCross::HasNonFile
    };
    let filters = PairFilters {
        left: SideFilter::Raw(&left_preds),
        right: SideFilter::Raw(&right_preds),
        cross: CrossFilter::Raw(&split.cross),
        non_file_pairs: &non_file_pairs,
        file_only_cross,
        stop_on_first,
    };
    dispatch_pair_pushed(select, filters, &sources, ctx, eval, emit)
}

/// Dispatch an eligible two-source select through sorted-band join or pushdown equijoin.
pub(crate) fn run_pair<S, E>(
    target: BandPairTarget<'_>,
    inputs: &[S],
    ctx: PairContext<'_, S::Cursor<'_>>,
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
    match try_run_band(target, inputs, ctx, eval, emit)? {
        BandHandled::Handled => Ok(BandHandled::Handled),
        BandHandled::Fallback => {
            run_pair_pushed(target, lhs, rhs, ctx, eval, emit)?;
            Ok(BandHandled::Handled)
        }
    }
}

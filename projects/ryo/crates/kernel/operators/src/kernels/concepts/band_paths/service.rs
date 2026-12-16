//! Evaluate sorted, indexed and product paths over a bound reader pair.
use super::interface::BandPathsServicePort;
use super::types::PairContext;
use super::types::{
    BandAttempt, BandEntry, BandIndex, BandInputs, BandKey, BandOrder, BandOutput, BandPlacement,
    BandPlan, BandSlot, BestCandidate, BitmapWord, BoundKindMatch, BucketSkew, CandidateKind,
    CandidateScore, ChosenPartner, ConjunctVerdict, CrossEquality, DomainTier, DriverFilter,
    DriverMatch, DriverRunState, DriverStep, EquijoinKeys, EquijoinPlan, EvaluatedBound,
    IndexedCandidate, KeyMatchKind, LocalEntry, LocalHashIndex, MatchedPair, MatchedSemiPair,
    OrientedKeyColumns, OutputOrder, PartnerChoiceInput, PartnerProbe, PartnerStep, PreparedSides,
    ProbeStop, ProbedAccess, RowBitmap, RowPresence, RunRange, ScanPartnerState, ScanStep,
    SearchBounds, TableProbeMode,
};
use crate::compare::collections::functions::interface::FunctionKind;
use crate::compare::schema::ScalarCell;
use crate::compare::types::{Comparator, PredicateOutcome, Scalar};
use crate::kernels::concepts::band::schema::{
    BandBound, BandDomain, BandEq, BandHandled, BandRequest, BandShape, BandSide, PairPhase,
    SplitPair,
};
use crate::kernels::concepts::band_path_binding::interface::BandPathBindingServicePort;
use crate::kernels::concepts::flat_eval::interface::FlatCompilerServicePort;
use crate::kernels::concepts::flat_eval::schema::{FlatCheck, FlatVerdict};
use crate::kernels::concepts::flat_rows::interface::FlatRowsServicePort as _;

use crate::operands::types::ProbeMark;
use crate::operator_catalog::collections::operators::select::types::{Candidates, Selection};
use crate::operator_catalog::concepts::paired_columns::schema::RowNumbers;
use crate::operator_catalog::concepts::select_execution::schema::{
    ColumnPredicate, Conjuncts, ScoredCandidate, SourcePredicate,
};
use crate::operator_catalog::concepts::select_execution::schema::{
    ColumnWordsMatch, Fallibility, PairDirection, SourceMask,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::steps::types::SourceOrdinal;
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHasher};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{
    CellKind, CellWord, Count, DirectSlice, KeyReach, RowCount, RowNumber,
};
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use ryo_tree::tree_read::types::Presence;
use std::borrow::Cow;
use std::hash::Hasher as _;

/// Opposite side of a two-source select.
const fn side_opposite(side: BandSide) -> BandSide {
    match side {
        BandSide::Left => BandSide::Right,
        BandSide::Right => BandSide::Left,
    }
}

/// Source ordinal corresponding to `side`.
fn side_ordinal(side: BandSide) -> SourceOrdinal {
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
        Scalar::Call(function, _) => match FunctionKind::from(*function) {
            FunctionKind::MakeText => Some(CellKind::Symbol),
            FunctionKind::Predicate => Some(CellKind::Flag),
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
        .any(|expr| Option::<SourceMask>::from(expr).is_none_or(|mask| (mask.0 & bit) != 0));
    if reads {
        ProbedAccess::ReadsProbed
    } else {
        ProbedAccess::KeptOnly
    }
}

/// Maximum contiguous partner row count scanned linearly regardless of driver size.
const SMALL_PARTNER_SCAN_LIMIT: usize = 4;

/// Maximum `driver_rows * partner_rows` product scanned linearly before building a postings index.
const SMALL_PAIR_PRODUCT_LIMIT: usize = 64;

/// Maximum contiguous single-source row count scanned linearly in `collect_filtered_rows`.
const SMALL_FILTER_SCAN_LIMIT: usize = 16;

/// Minimum `EveryPiece` cross-file partner row count required to flip to build-small / scan-large.
const ASYMMETRIC_SCAN_MIN_PARTNER: usize = 4_096;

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

/// Partition flattened two-source conjuncts into constant, left-only, right-only, and cross-source groups.
fn split_pair(condition: &Scalar) -> Option<SplitPair<'_>> {
    let mut split = SplitPair {
        constants: Vec::new(),
        left: Vec::new(),
        right: Vec::new(),
        cross: Vec::new(),
    };
    if !matches!(condition, Scalar::And(..)) {
        match Option::<SourceMask>::from(condition)?.0 {
            0 => split.constants.push(condition),
            1 => split.left.push(condition),
            2 => split.right.push(condition),
            _ => split.cross.push(condition),
        }
        return Some(split);
    }
    let Conjuncts(conjuncts) = Conjuncts::from(condition);
    for conjunct in conjuncts {
        match Option::<SourceMask>::from(conjunct)?.0 {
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
        if si != side_ordinal(probed_side)
            || Option::<SourceMask>::from(kept_expr) != Some(kept_mask)
        {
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
pub(super) fn classify_band(condition: &Scalar, probed_side: BandSide) -> Option<BandShape<'_>> {
    classify_band_for_phase(condition, probed_side, PairPhase::CrossFile)
}

/// Decompose a two-source select condition for sorted-band execution, eliding redundant
/// `CellKind::File` equalities when running in `PairPhase::SingleFileClean`.
fn classify_band_for_phase(
    condition: &Scalar,
    probed_side: BandSide,
    phase: PairPhase,
) -> Option<BandShape<'_>> {
    if Fallibility::from(condition) == Fallibility::Fallible {
        return None;
    }
    let elide_file_eq = phase == PairPhase::SingleFileClean;
    let kept_side = side_opposite(probed_side);
    let kept_mask = side_mask(kept_side);
    let probed_mask = side_mask(probed_side);
    let Conjuncts(conjuncts) = Conjuncts::from(condition);
    let mut constants = Vec::new();
    let mut kept_filters = Vec::new();
    let mut probed_filters = Vec::new();
    let mut eqs = Vec::new();
    let mut band: Option<BandSlot<'_>> = None;
    let mut rest = Vec::new();

    for conjunct in conjuncts {
        let mask = Option::<SourceMask>::from(conjunct)?;
        if mask == SourceMask(0) {
            constants.push(conjunct);
        } else if mask == kept_mask {
            kept_filters.push(conjunct);
        } else if mask == probed_mask {
            probed_filters.push(conjunct);
        } else if elide_file_eq
            && cross_equality(conjunct).is_some_and(|eq| eq.kind == CellKind::File)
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

/// Pick the best indexable single-source candidate (`col = lit` or `col IN [...]`) among `preds`,
/// returning its index in `preds` alongside the candidate.
fn best_single_candidate(preds: &[&Scalar], side: BandSide) -> Option<IndexedCandidate> {
    let source_ordinal = side_ordinal(side);
    let mut best: Option<BestCandidate> = None;
    for (idx, pred) in preds.iter().enumerate() {
        let Some(scored) = Option::<ScoredCandidate>::from(SourcePredicate(pred, source_ordinal))
        else {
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
        let score = CandidateScore {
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
) -> Cow<'b, [&'a Scalar]> {
    let Some(column) = bucket_col else {
        return Cow::Borrowed(preds);
    };
    let source_ordinal = side_ordinal(side);
    Cow::Owned(
        preds
            .iter()
            .copied()
            .filter(|pred| {
                ColumnWordsMatch::from(ColumnPredicate(pred, source_ordinal, column))
                    != ColumnWordsMatch::Matched
            })
            .collect(),
    )
}

/// Extract a direct same-kind column equality `(0, left) = (1, right)` from one cross conjunct.
fn cross_equality(conjunct: &Scalar) -> Option<CrossEquality> {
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
            return Some(CrossEquality {
                left: *left,
                right: *right,
                kind: *left_kind,
            });
        }
    }
    None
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

/// Hash composite keys in column order. A missing word rejects the entire key.
/// A band with no partition columns uses a single run, unlike local joins.
#[inline]
fn hash_words(
    mut words: impl ExactSizeIterator<Item = CellWord>,
    empty: Option<BandKey>,
) -> Option<BandKey> {
    match words.len() {
        0 => empty,
        1 => {
            let word = u64::from(words.next()?);
            (word != u64::MAX).then_some(BandKey(word))
        }
        _ => {
            let mut hasher = FxHasher::default();
            for word in words {
                let word = u64::from(word);
                if word == u64::MAX {
                    return None;
                }
                hasher.write_u64(word);
            }
            Some(BandKey(hasher.finish()))
        }
    }
}

/// Group non-null local keys into contiguous runs.
fn build_local_index(
    rows_with_keys: impl ExactSizeIterator<Item = Option<LocalEntry>>,
) -> LocalHashIndex {
    let mut entries = Vec::with_capacity(rows_with_keys.len());
    entries.extend(rows_with_keys.flatten());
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

/// Resolve a slice of column cursors for `side` from `columns`.
fn side_cursors<'a, C>(
    columns: &'a [Vec<C>],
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

/// Build column pairs in `(driver, partner)` orientation from `non_file_pairs`.
fn oriented_pairs(direction: PairDirection, pairs: &[CrossEquality]) -> OrientedKeyColumns {
    let (driver, partner) = pairs
        .iter()
        .map(|eq| match direction {
            PairDirection::Forward => (eq.left, eq.right),
            PairDirection::Reversed => (eq.right, eq.left),
        })
        .unzip();
    OrientedKeyColumns { driver, partner }
}

/// Select `TableProbeMode` for `TableIndex`: route `FilePieces` populations through `matching`/`find`.
const fn table_probe_mode(partner_reach: KeyReach) -> TableProbeMode {
    match partner_reach {
        KeyReach::FilePieces => TableProbeMode::MatchPieces,
        KeyReach::EveryPiece => TableProbeMode::BorrowRows,
    }
}

/// Collect distinct non-`File` cross-source equality column pairs from `cross`.
fn non_file_equalities(cross: &[&Scalar]) -> Vec<CrossEquality> {
    let mut pairs = Vec::new();
    for &conj in cross {
        if let Some(eq) = cross_equality(conj)
            && eq.kind != CellKind::File
            && !pairs
                .iter()
                .any(|prior: &CrossEquality| prior.left == eq.left && prior.right == eq.right)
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
            !cross_equality(conj).is_some_and(|eq| {
                (key_match == KeyMatchKind::ExactSingle
                    && eq.left == keys.left
                    && eq.right == keys.right)
                    || (elide_file && eq.kind == CellKind::File)
            })
        })
        .collect()
}

/// Look up the contiguous run for a non-null local index key.
fn local_rows(index: &LocalHashIndex, key: Option<BandKey>) -> Option<&[RowNumber]> {
    let range = index.runs.get(&key?)?;
    Some(
        index
            .rows
            .get(usize::from(range.start)..usize::from(range.end))
            .unwrap_or(&[]),
    )
}

/// Stop at the first rejected constant without evaluating later operands.
fn conjunction(
    values: impl Iterator<Item = Result<ScalarCell, OperatorFault>>,
) -> Result<ConjunctVerdict, OperatorFault> {
    for value in values {
        if PredicateOutcome::from(value?) != PredicateOutcome::Holds {
            return Ok(ConjunctVerdict::Fails);
        }
    }
    Ok(ConjunctVerdict::Holds)
}

/// Preserve the direct single-word key and reject missing words before hashing the tail.
fn hash_kept_row(
    mut cells: impl ExactSizeIterator<Item = Result<ScalarCell, OperatorFault>>,
) -> Result<Option<BandKey>, OperatorFault> {
    let Some(first) = cells.next() else {
        return Ok(Some(BandKey(0)));
    };
    let word = u64::from(first?.1);
    if word == u64::MAX {
        return Ok(None);
    }
    if cells.len() == 0 {
        return Ok(Some(BandKey(word)));
    }
    let mut hasher = FxHasher::default();
    hasher.write_u64(word);
    for cell in cells {
        let next = u64::from(cell?.1);
        if next == u64::MAX {
            return Ok(None);
        }
        hasher.write_u64(next);
    }
    Ok(Some(BandKey(hasher.finish())))
}

/// Reject missing values or overflowing strict endpoints immediately, then intersect all bounds.
fn compute_bounds(
    shape: &BandShape<'_>,
    values: impl Iterator<Item = Result<EvaluatedBound, OperatorFault>>,
) -> Result<Option<SearchBounds>, OperatorFault> {
    let (mut lo, mut hi) = (i64::MIN, i64::MAX);
    let mut kind_match = BoundKindMatch::Uniform;
    for bound in values {
        let EvaluatedBound { op, value: val } = bound?;
        if u64::from(val.1) == u64::MAX {
            return Ok(None);
        }
        if val.0 != shape.band_kind {
            kind_match = BoundKindMatch::Mixed;
            continue;
        }
        let bound_val = to_band_ord(shape.band_domain, val.1).0;
        match op {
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
/// A scan binds one reader pair and one publication stream for both algorithms.
#[derive(Clone)]
pub(super) struct BandPathsService<I, R, W> {
    /// Recorder for ordered and pushed attempts.
    kit: I,
    /// Reader and compiler chosen for this scan.
    read: R,
    /// The retained evaluator and publisher.
    write: W,
}
impl<I: Instruments> BandPathsService<I, (), ()> {
    /// Keep the chosen observer on the worker between scans.
    pub(super) const fn new(kit: I) -> Self {
        Self {
            kit,
            read: (),
            write: (),
        }
    }
}

impl<I: Instruments> BandPathBindingServicePort for BandPathsService<I, (), ()> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.kit
    }
    type Paths<'scan, 'read, 'cols, S, P, E, F>
        = BandPathsService<&'scan I, BandInputs<'scan, 'read, 'cols, S, P>, BandOutput<E, F>>
    where
        Self: 'scan,
        'cols: 'read,
        'read: 'scan,
        S: TableRead + 'cols,
        P: FlatCompilerServicePort<'read, S::Cursor<'cols>> + 'scan,
        E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
        F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan;
}

impl<
    'inputs,
    'scan,
    'cols: 'read,
    'read: 'scan,
    B: BandPathBindingServicePort<Kit = I>,
    I: Instruments,
    S,
    E,
    F,
    P,
>
    From<(
        &'scan B,
        &'inputs [&'scan S],
        PairContext<'read, S::Cursor<'cols>>,
        &'scan P,
        E,
        F,
    )> for BandPathsService<&'scan I, BandInputs<'scan, 'read, 'cols, S, P>, BandOutput<E, F>>
where
    S: TableRead + 'cols,
    P: FlatCompilerServicePort<'read, S::Cursor<'cols>>,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
    F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
{
    fn from(
        (policy, sources, ctx, compiler, eval, emit): (
            &'scan B,
            &'inputs [&'scan S],
            PairContext<'read, S::Cursor<'cols>>,
            &'scan P,
            E,
            F,
        ),
    ) -> Self {
        let inputs = match sources {
            [left, right] => Some([*left, *right]),
            _ => None,
        };
        Self {
            kit: policy.observer(),
            read: BandInputs {
                inputs,
                ctx,
                compiler,
            },
            write: BandOutput { eval, emit },
        }
    }
}
impl<'scan, 'cols: 'read, 'read: 'scan, S, E, F, P>
    BandAttempt<'_, BandInputs<'scan, 'read, 'cols, S, P>, BandOutput<E, F>>
where
    S: TableRead + 'cols,
    P: FlatCompilerServicePort<'read, S::Cursor<'cols>>,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
    F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
{
    /// Resolve either side without introducing a second reader selection in the plan.
    fn source(&self, side: BandSide) -> Result<&'scan S, OperatorFault> {
        let [left, right] = self.read.inputs.ok_or(OperatorFault::ShapeMismatch)?;
        Ok(match side {
            BandSide::Left => left,
            BandSide::Right => right,
        })
    }
    /// Build the sorted probed layout and hash-key run index.
    fn build_band_index(
        &self,
        probed_rows: &[RowNumber],
        shape: &BandShape<'_>,
    ) -> Result<BandIndex, OperatorFault> {
        let probed_source = self.source(shape.probed_side)?;
        let band_cursor = probed_source.column(shape.band_col);
        let mut layout = Vec::with_capacity(probed_rows.len());
        for &row in probed_rows {
            let Some(key) = hash_words(
                shape
                    .eqs
                    .iter()
                    .map(|eq| probed_source.column(eq.probed_col).at(row)),
                Some(BandKey(0)),
            ) else {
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
        Ok(BandIndex { layout, runs })
    }

    /// Sample up to 8 evenly spaced rows of `partner` on `partner_col` to detect skewed buckets.
    fn partner_bucket_skew(
        &self,
        side: BandSide,
        partner_col: ColumnNumber,
        partner_total: RowCount,
    ) -> Result<BucketSkew, OperatorFault> {
        const SAMPLE_COUNT: usize = 8;
        const SKEW_BUCKET_THRESHOLD: usize = 64;
        let partner = self.source(side)?;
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
            if partner
                .find(partner_col, key)
                .nth(SKEW_BUCKET_THRESHOLD)
                .is_some()
            {
                return Ok(BucketSkew::Skewed);
            }
        }
        Ok(BucketSkew::Selective)
    }

    /// Collect the rows of `source` that satisfy `preds`, using piece-routed lookups when an indexable predicate exists.
    fn collect_filtered_rows(
        self,
        side: BandSide,
        preds: &[&Scalar],
    ) -> Result<Vec<RowNumber>, OperatorFault> {
        let source = self.source(side)?;
        let columns = self.read.ctx.columns;
        let phase = self.read.ctx.phase;
        let mut cur = [RowNumber::from(0); 2];
        if preds.is_empty() {
            return Ok(RowNumbers::try_from(source.rows())?.collect());
        }
        if let Some(IndexedCandidate {
            index: cand_idx,
            candidate,
        }) = best_single_candidate(preds, side)
        {
            let skip_index = usize::from(source.rows()) <= SMALL_FILTER_SCAN_LIMIT
                && (phase == PairPhase::CrossFile
                    || match &candidate {
                        Candidates::Literal { column, .. } | Candidates::Member { column, .. } => {
                            columns
                                .get(usize::from(side_ordinal(side)))
                                .and_then(|cols| {
                                    cols.get(
                                        usize::try_from(u32::from(*column)).unwrap_or(usize::MAX),
                                    )
                                })
                                .is_some_and(|cursor| {
                                    matches!(cursor.direct_slice(), DirectSlice::Contiguous(_))
                                })
                        }
                        Candidates::All | Candidates::Pair { .. } => false,
                    });
            if !skip_index {
                let mut initial = Vec::new();
                match candidate {
                    Candidates::Literal { column, key } => {
                        TableRead::matching(source, column, key, &mut initial);
                    }
                    Candidates::Member { column, keys } => {
                        for &key in keys.as_ref() {
                            initial.extend(source.find(column, key.0.into()));
                        }
                        initial.sort_unstable();
                        initial.dedup();
                    }
                    Candidates::All | Candidates::Pair { .. } => {}
                }
                let residual = preds
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, &pred)| (idx != usize::from(cand_idx)).then_some(pred))
                    .collect::<Vec<_>>();
                let checks = self.read.compiler.compile_checks(&residual);
                if checks.is_empty() {
                    return Ok(initial);
                }
                let mut kept = Vec::with_capacity(initial.len());
                let mut predicate = self.read.compiler.predicate()(&checks, &mut self.write.eval);
                for row in initial {
                    set_side(&mut cur, side, row);
                    if predicate.evaluate(&cur)? == FlatVerdict::Holds {
                        kept.push(row);
                    }
                }
                return Ok(kept);
            }
        }
        let checks = self.read.compiler.compile_checks(preds);
        if checks.is_empty() {
            return Ok(RowNumbers::try_from(source.rows())?.collect());
        }
        let mut kept = Vec::new();
        let mut predicate = self.read.compiler.predicate()(&checks, &mut self.write.eval);
        for row in RowNumbers::try_from(source.rows())? {
            set_side(&mut cur, side, row);
            if predicate.evaluate(&cur)? == FlatVerdict::Holds {
                kept.push(row);
            }
        }
        Ok(kept)
    }
    /// Decide whether a two-source select should use sorted-band and select its plan.
    fn select_band_plan<'a>(
        &self,
        select: &'a Selection,
        args_probe: &ProbeMark,
        phase: PairPhase,
    ) -> Option<BandPlan<'a>> {
        if has_band_inequality(&select.condition) == Presence::Absent
            || Fallibility::from(&select.condition) == Fallibility::Fallible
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
                        let Conjuncts(conjuncts) = Conjuncts::from(&select.condition);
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
                    Candidates::All | Candidates::Literal { .. } | Candidates::Member { .. } => {
                        false
                    }
                };
                if has_strong_eq {
                    return None;
                }
                let shape = match (
                    classify_band_for_phase(&select.condition, BandSide::Right, phase),
                    classify_band_for_phase(&select.condition, BandSide::Left, phase),
                ) {
                    (Some(shape_rhs), Some(shape_lhs)) => {
                        let [lhs, rhs] = self.read.inputs?;
                        if usize::from(lhs.rows()) < usize::from(rhs.rows()) {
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
    /// Verify multi-key equality rechecks, mixed-kind bounds, and compiled residual predicates for one candidate.
    fn candidate_holds(
        self,
        shape: &BandShape<'_>,
        rest_checks: &[FlatCheck<'_, S::Cursor<'cols>>],
        kind_match: BoundKindMatch,
        cur_pair: [RowNumber; 2],
    ) -> Result<ConjunctVerdict, OperatorFault> {
        if shape.eqs.len() > 1 {
            for eq in &shape.eqs {
                if PredicateOutcome::from((self.write.eval)(eq.original, &cur_pair)?)
                    != PredicateOutcome::Holds
                {
                    return Ok(ConjunctVerdict::Fails);
                }
            }
        }
        if kind_match == BoundKindMatch::Mixed {
            for bound in &shape.bounds {
                if PredicateOutcome::from((self.write.eval)(bound.original, &cur_pair)?)
                    != PredicateOutcome::Holds
                {
                    return Ok(ConjunctVerdict::Fails);
                }
            }
        }
        if self.read.compiler.predicate()(rest_checks, &mut self.write.eval).evaluate(&cur_pair)?
            == FlatVerdict::Holds
        {
            Ok(ConjunctVerdict::Holds)
        } else {
            Ok(ConjunctVerdict::Fails)
        }
    }
    /// Choose the single matching probed row for a `StopOnFirst` semi-join within `band_slice`.
    fn pick_semi_match(
        self,
        shape: &BandShape<'_>,
        rest_checks: &[FlatCheck<'_, S::Cursor<'cols>>],
        band_slice: &[BandEntry],
        probed_access: ProbedAccess,
        kind_match: BoundKindMatch,
        cur: &mut [RowNumber; 2],
    ) -> Result<Option<RowNumber>, OperatorFault> {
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
                if BandAttempt::from((self.read, &mut *self.write)).candidate_holds(
                    shape,
                    rest_checks,
                    kind_match,
                    *cur,
                )? == ConjunctVerdict::Holds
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
            if BandAttempt::from((self.read, &mut *self.write)).candidate_holds(
                shape,
                rest_checks,
                kind_match,
                *cur,
            )? == ConjunctVerdict::Holds
            {
                best = Some(entry.row);
            }
        }
        Ok(best)
    }
    /// Probe `index` for every surviving `kept_row`, emitting matching row pairs via `emit`.
    fn probe_band_rows(
        self,
        select: &Selection,
        plan: &BandPlan<'_>,
        rest_checks: &[FlatCheck<'_, S::Cursor<'cols>>],
        index: &BandIndex,
        kept_rows: &[RowNumber],
    ) -> Result<(), OperatorFault> {
        let shape = &plan.shape;
        let probed_access = values_use_source(&select.values, shape.probed_side);
        let mut matched_pairs: Vec<MatchedPair> = Vec::new();
        let mut per_row_probed: Vec<RowNumber> = Vec::new();

        for &kept_row in kept_rows {
            let mut cur = [RowNumber::from(0); 2];
            set_side(&mut cur, shape.kept_side, kept_row);
            let Some(key) = hash_kept_row(
                shape
                    .eqs
                    .iter()
                    .map(|eq| (self.write.eval)(eq.kept_expr, &cur)),
            )?
            else {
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
            let Some(bounds) = compute_bounds(
                shape,
                shape.bounds.iter().map(|bound| {
                    (self.write.eval)(bound.kept_expr, &cur).map(|value| EvaluatedBound {
                        op: bound.op,
                        value,
                    })
                }),
            )?
            else {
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
                    if let Some(p_row) = BandAttempt::from((self.read, &mut *self.write))
                        .pick_semi_match(
                            shape,
                            rest_checks,
                            band_slice,
                            probed_access,
                            bounds.kind_match,
                            &mut cur,
                        )?
                    {
                        set_side(&mut cur, shape.probed_side, p_row);
                        (self.write.emit)(cur, &mut self.write.eval)?;
                    }
                }
                ProbeStop::Exhaustive => {
                    per_row_probed.clear();
                    for entry in band_slice {
                        set_side(&mut cur, shape.probed_side, entry.row);
                        if BandAttempt::from((self.read, &mut *self.write)).candidate_holds(
                            shape,
                            rest_checks,
                            bounds.kind_match,
                            cur,
                        )? == ConjunctVerdict::Holds
                        {
                            per_row_probed.push(entry.row);
                        }
                    }
                    match shape.kept_side {
                        BandSide::Left => {
                            per_row_probed.sort_unstable();
                            for &p_row in &per_row_probed {
                                (self.write.emit)([kept_row, p_row], &mut self.write.eval)?;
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
        self.emit_reordered_pairs(matched_pairs)
    }
    /// Emit buffered pairs restored into `(lhs, rhs)` encounter order.
    fn emit_reordered_pairs(
        self,
        mut matched_pairs: Vec<MatchedPair>,
    ) -> Result<(), OperatorFault> {
        if !matched_pairs.is_empty() {
            matched_pairs.sort_unstable();
            for pair in matched_pairs {
                (self.write.emit)([pair.left, pair.right], &mut self.write.eval)?;
            }
        }
        Ok(())
    }
    /// Return a contiguous partner cursor when linear scanning beats building a postings index.
    fn linear_partner_cursor(
        &self,
        partner_side: BandSide,
        partner_col: ColumnNumber,
        partner_count: Count,
        driver_est: Count,
        phase: PairPhase,
    ) -> Option<S::Cursor<'cols>> {
        let partner_len = usize::from(partner_count);
        let driver_len = usize::from(driver_est);
        if partner_len > SMALL_PARTNER_SCAN_LIMIT
            && driver_len.saturating_mul(partner_len) > SMALL_PAIR_PRODUCT_LIMIT
        {
            return None;
        }
        let source = self
            .read
            .ctx
            .columns
            .get(usize::from(side_ordinal(partner_side)))?;
        let Ok(offset) = usize::try_from(u32::from(partner_col)) else {
            return None;
        };
        let partner_key = source.get(offset)?;
        (phase == PairPhase::CrossFile
            || matches!(partner_key.direct_slice(), DirectSlice::Contiguous(_)))
        .then_some(*partner_key)
    }

    /// Build a `PartnerProbe::ScanPartner` choice when an asymmetric cross-file `EveryPiece` join
    /// should index the smaller driver side and stream-scan `partner` sequentially instead of building
    /// a whole-table `ColumnIndex` on `partner`.
    fn maybe_scan_partner<'a>(
        &self,
        input: &PartnerChoiceInput<'a, '_>,
        effective_partner_len: Count,
        filtered: Option<Vec<RowNumber>>,
        checks: Vec<FlatCheck<'a, S::Cursor<'cols>>>,
    ) -> Option<ChosenPartner<'a, S::Cursor<'cols>>>
    where
        'scan: 'a,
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
        let d_cols = side_cursors(self.read.ctx.columns, input.driver_side, &key_cols.driver)?;
        let p_cols = side_cursors(self.read.ctx.columns, input.partner_side, &key_cols.partner)?;
        let key_match = if d_cols.len() == 1 {
            KeyMatchKind::ExactSingle
        } else {
            KeyMatchKind::HashedComposite
        };
        Some(ChosenPartner {
            probe: PartnerProbe::ScanPartner {
                driver_cols: d_cols,
                partner_cols: p_cols,
                filtered,
            },
            checks,
            key_match,
        })
    }

    /// Choose the partner lookup strategy when `p_rows` already prefiltered the partner table.
    fn choose_prefiltered_partner<'a>(
        &self,
        input: &PartnerChoiceInput<'a, '_>,
        p_rows: Vec<RowNumber>,
        partner_rows: RowCount,
    ) -> ChosenPartner<'a, S::Cursor<'cols>>
    where
        'scan: 'a,
    {
        let partner_total = usize::from(partner_rows);
        let p_len = p_rows.len();
        if let Some(partner_key) = self.linear_partner_cursor(
            input.partner_side,
            input.partner_col,
            Count::from(p_len),
            input.driver_est,
            input.phase,
        ) {
            return ChosenPartner {
                probe: PartnerProbe::LinearScan {
                    partner_key,
                    partner_len: partner_rows,
                    filtered: Some(p_rows),
                },
                checks: Vec::new(),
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
                side_cursors(self.read.ctx.columns, input.driver_side, &key_cols.driver),
                side_cursors(self.read.ctx.columns, input.partner_side, &key_cols.partner),
            ) {
                let key_match = if d_cols.len() == 1 {
                    KeyMatchKind::ExactSingle
                } else {
                    KeyMatchKind::HashedComposite
                };
                let index = build_local_index(p_rows.iter().map(|&row| {
                    hash_words(p_cols.iter().map(|column| column.at(row)), None)
                        .map(|key| LocalEntry { key, row })
                }));
                return ChosenPartner {
                    probe: PartnerProbe::LocalIndex {
                        driver_cols: d_cols,
                        index,
                    },
                    checks: Vec::new(),
                    key_match,
                };
            }
        }
        if let Some(scan) =
            self.maybe_scan_partner(input, Count::from(p_len), Some(p_rows.clone()), Vec::new())
        {
            return scan;
        }
        let bitmap = build_row_bitmap(Count::from(partner_total), &p_rows);
        ChosenPartner {
            probe: PartnerProbe::TableIndex {
                partner_col: input.partner_col,
                bitmap: Some(bitmap),
                mode: table_probe_mode(input.partner_reach),
            },
            checks: Vec::new(),
            key_match: KeyMatchKind::ExactSingle,
        }
    }

    /// Select the partner lookup strategy (`LinearScan`, `LocalIndex`, `TableIndex` with bitmap, or plain `TableIndex`).
    fn choose_partner_probe<'a>(
        self,
        input: PartnerChoiceInput<'a, '_>,
    ) -> Result<Option<ChosenPartner<'a, S::Cursor<'cols>>>, OperatorFault>
    where
        'scan: 'a,
    {
        let columns = self.read.ctx.columns;
        let partner = self.source(input.partner_side)?;
        let partner_rows = partner.rows();
        let partner_total = usize::from(partner_rows);
        let driver_est = usize::from(input.driver_est);
        if driver_est == 0 || partner_total == 0 {
            return Ok(None);
        }
        if let Some(p_rows) = input.partner_prefiltered {
            let meta = PartnerChoiceInput {
                partner_prefiltered: None,
                ..input
            };
            return Ok(Some(self.choose_prefiltered_partner(
                &meta,
                p_rows,
                partner_rows,
            )));
        }
        if let Some(partner_key) = self.linear_partner_cursor(
            input.partner_side,
            input.partner_col,
            Count::from(partner_total),
            input.driver_est,
            input.phase,
        ) {
            return Ok(Some(ChosenPartner {
                probe: PartnerProbe::LinearScan {
                    partner_key,
                    partner_len: partner_rows,
                    filtered: None,
                },
                checks: self.read.compiler.compile_checks(input.partner_preds),
                key_match: KeyMatchKind::ExactSingle,
            }));
        }
        if let Some(scan) = self.maybe_scan_partner(
            &input,
            Count::from(partner_total),
            None,
            self.read.compiler.compile_checks(input.partner_preds),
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
                && self.partner_bucket_skew(
                    input.partner_side,
                    input.partner_col,
                    partner_rows,
                )? == BucketSkew::Skewed);
        if input.non_file_pairs.len() >= 2
            && composite_worthwhile
            && partner_total > 0
            && usize::from(input.driver_est).saturating_mul(4) >= partner_total
        {
            let p_rows = BandAttempt::from((self.read, &mut *self.write))
                .collect_filtered_rows(input.partner_side, input.partner_preds)?;
            if p_rows.is_empty() {
                return Ok(None);
            }
            let key_cols = oriented_pairs(input.direction, input.non_file_pairs);
            if let (Some(d_cols), Some(p_cols)) = (
                side_cursors(columns, input.driver_side, &key_cols.driver),
                side_cursors(columns, input.partner_side, &key_cols.partner),
            ) {
                let index = build_local_index(p_rows.iter().map(|&row| {
                    hash_words(p_cols.iter().map(|column| column.at(row)), None)
                        .map(|key| LocalEntry { key, row })
                }));
                return Ok(Some(ChosenPartner {
                    probe: PartnerProbe::LocalIndex {
                        driver_cols: d_cols,
                        index,
                    },
                    checks: Vec::new(),
                    key_match: KeyMatchKind::HashedComposite,
                }));
            }
        }
        Ok(Some(ChosenPartner {
            probe: PartnerProbe::TableIndex {
                partner_col: input.partner_col,
                bitmap: None,
                mode: table_probe_mode(input.partner_reach),
            },
            checks: self.read.compiler.compile_checks(input.partner_preds),
            key_match: KeyMatchKind::ExactSingle,
        }))
    }
    /// Pre-filter whichever sides carry an indexable single-source predicate and choose join direction.
    fn prepare_equijoin_sides<'b, 'a>(
        self,
        split: &'b SplitPair<'a>,
        stop_on_first: Option<PairDirection>,
    ) -> Result<Option<PreparedSides<'b, 'a>>, OperatorFault> {
        let [lhs, rhs] = self.read.inputs.ok_or(OperatorFault::ShapeMismatch)?;
        let left_preds = strip_bucketed(&split.left, BandSide::Left, self.read.ctx.bucketed[0]);
        let right_preds = strip_bucketed(&split.right, BandSide::Right, self.read.ctx.bucketed[1]);
        let left_indexed = if !left_preds.is_empty()
            && usize::from(lhs.rows()) > SMALL_FILTER_SCAN_LIMIT
            && best_single_candidate(&left_preds, BandSide::Left).is_some()
        {
            let rows = BandAttempt::from((self.read, &mut *self.write))
                .collect_filtered_rows(BandSide::Left, &left_preds)?;
            if rows.is_empty() {
                return Ok(None);
            }
            Some(rows)
        } else {
            None
        };
        let right_indexed = if !right_preds.is_empty()
            && usize::from(rhs.rows()) > SMALL_FILTER_SCAN_LIMIT
            && best_single_candidate(&right_preds, BandSide::Right).is_some()
        {
            let rows = BandAttempt::from((self.read, &mut *self.write))
                .collect_filtered_rows(BandSide::Right, &right_preds)?;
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
            left_preds,
            right_preds,
            left_indexed,
            right_indexed,
            direction,
            stop,
        }))
    }
    /// Run a two-source equijoin with filter pushdown, smaller-side driving, partner reuse,
    /// and composite local indexing when beneficial.
    fn run_equijoin_pushed(
        self,
        split: &SplitPair<'_>,
        keys: EquijoinKeys,
        stop_on_first: Option<PairDirection>,
    ) -> Result<(), OperatorFault> {
        let Some(sides) = BandAttempt::from((self.read, &mut *self.write))
            .prepare_equijoin_sides(split, stop_on_first)?
        else {
            return Ok(());
        };
        let (
            driver_side,
            partner_side,
            driving_col,
            partner_col,
            driver_preds,
            partner_preds,
            driver_prefiltered,
            partner_prefiltered,
            order,
        ) = match sides.direction {
            PairDirection::Forward => (
                BandSide::Left,
                BandSide::Right,
                keys.left,
                keys.right,
                sides.left_preds,
                sides.right_preds,
                sides.left_indexed,
                sides.right_indexed,
                OutputOrder::Direct,
            ),
            PairDirection::Reversed => (
                BandSide::Right,
                BandSide::Left,
                keys.right,
                keys.left,
                sides.right_preds,
                sides.left_preds,
                sides.right_indexed,
                sides.left_indexed,
                if sides.stop == ProbeStop::Exhaustive {
                    OutputOrder::ReorderByLeft
                } else {
                    OutputOrder::Direct
                },
            ),
        };
        let driver = self.source(driver_side)?;
        let driver_est = driver_prefiltered
            .as_ref()
            .map_or_else(|| usize::from(driver.rows()), Vec::len);
        let non_file_pairs = non_file_equalities(&split.cross);
        let driver_checks = if driver_prefiltered.is_some() {
            Vec::new()
        } else {
            self.read.compiler.compile_checks(&driver_preds)
        };
        let partner_reach = match partner_side {
            BandSide::Left => self.read.ctx.reaches[0],
            BandSide::Right => self.read.ctx.reaches[1],
        };
        let phase = self.read.ctx.phase;
        let Some(chosen) = BandAttempt::from((self.read, &mut *self.write)).choose_partner_probe(
            PartnerChoiceInput {
                direction: sides.direction,
                driver_side,
                partner_side,
                driving_col,
                partner_col,
                partner_preds: &partner_preds,
                partner_prefiltered,
                driver_est: Count::from(driver_est),
                non_file_pairs: &non_file_pairs,
                phase,
                partner_reach,
            },
        )?
        else {
            return Ok(());
        };
        let residual_cross =
            residual_cross_preds(&split.cross, keys, chosen.key_match, self.read.ctx.phase);
        let plan = EquijoinPlan {
            driver_side,
            partner_side,
            driving_col,
            driver_checks,
            partner_checks: chosen.checks,
            cross_checks: self.read.compiler.compile_checks(&residual_cross),
            driver_prefiltered,
            probe: chosen.probe,
            stop: sides.stop,
            order,
        };
        self.execute_equijoin_plan(plan)
    }
    /// Evaluate partner/cross checks and emit (or buffer) one matched `(driver, partner)` pair.
    fn accept_partner_row(
        self,
        plan: &EquijoinPlan<'_, S::Cursor<'cols>>,
        cur: &mut [RowNumber; 2],
        p_row: RowNumber,
        matched_pairs: &mut Vec<MatchedPair>,
    ) -> Result<PartnerStep, OperatorFault> {
        set_side(cur, plan.partner_side, p_row);
        if (!plan.partner_checks.is_empty()
            && self.read.compiler.predicate()(&plan.partner_checks, &mut self.write.eval)
                .evaluate(cur)?
                != FlatVerdict::Holds)
            || (!plan.cross_checks.is_empty()
                && self.read.compiler.predicate()(&plan.cross_checks, &mut self.write.eval)
                    .evaluate(cur)?
                    != FlatVerdict::Holds)
        {
            return Ok(PartnerStep::Continue);
        }
        match plan.order {
            OutputOrder::ReorderByLeft => matched_pairs.push(MatchedPair {
                left: cur[0],
                right: cur[1],
            }),
            OutputOrder::Direct => (self.write.emit)(*cur, &mut self.write.eval)?,
        }
        Ok(if plan.stop == ProbeStop::StopOnFirst {
            PartnerStep::Stop
        } else {
            PartnerStep::Continue
        })
    }
    /// Probe `driver_index` for one streamed `partner` row `p_row` and record accepted matches.
    fn probe_streamed_partner_row(
        self,
        plan: &EquijoinPlan<'_, S::Cursor<'cols>>,
        driver_index: &LocalHashIndex,
        partner_cols: &[&S::Cursor<'_>],
        p_row: RowNumber,
        state: &mut ScanPartnerState,
    ) -> Result<ScanStep, OperatorFault> {
        let Some(key) = hash_words(partner_cols.iter().map(|column| column.at(p_row)), None) else {
            return Ok(ScanStep::Continue);
        };
        let Some(range) = driver_index.runs.get(&key) else {
            return Ok(ScanStep::Continue);
        };
        set_side(&mut state.cur, plan.partner_side, p_row);
        if !plan.partner_checks.is_empty()
            && self.read.compiler.predicate()(&plan.partner_checks, &mut self.write.eval)
                .evaluate(&state.cur)?
                != FlatVerdict::Holds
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
            if !plan.cross_checks.is_empty()
                && self.read.compiler.predicate()(&plan.cross_checks, &mut self.write.eval)
                    .evaluate(&state.cur)?
                    != FlatVerdict::Holds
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
    fn execute_scan_partner(
        self,
        mut plan: EquijoinPlan<'_, S::Cursor<'cols>>,
        driver_cols: &[&S::Cursor<'_>],
        partner_cols: &[&S::Cursor<'_>],
        partner_filtered: Option<Vec<RowNumber>>,
    ) -> Result<(), OperatorFault> {
        let driver = self.source(plan.driver_side)?;
        let kept_rows = if let Some(filtered) = plan.driver_prefiltered.take() {
            filtered
        } else {
            let rows = RowNumbers::try_from(driver.rows())?;
            if plan.driver_checks.is_empty() {
                rows.collect()
            } else {
                let mut cur = [RowNumber::from(0); 2];
                let mut kept = Vec::new();
                let mut predicate =
                    self.read.compiler.predicate()(&plan.driver_checks, &mut self.write.eval);
                for row in rows {
                    set_side(&mut cur, plan.driver_side, row);
                    if predicate.evaluate(&cur)? == FlatVerdict::Holds {
                        kept.push(row);
                    }
                }
                kept
            }
        };
        if kept_rows.is_empty() {
            return Ok(());
        }
        let driver_index = build_local_index(kept_rows.iter().map(|&row| {
            hash_words(driver_cols.iter().map(|column| column.at(row)), None)
                .map(|key| LocalEntry { key, row })
        }));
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
                if BandAttempt::from((self.read, &mut *self.write)).probe_streamed_partner_row(
                    &plan,
                    &driver_index,
                    partner_cols,
                    p_row,
                    &mut state,
                )? == ScanStep::Done
                {
                    break;
                }
            }
        } else {
            for p_row in RowNumbers::try_from(self.source(plan.partner_side)?.rows())? {
                if BandAttempt::from((self.read, &mut *self.write)).probe_streamed_partner_row(
                    &plan,
                    &driver_index,
                    partner_cols,
                    p_row,
                    &mut state,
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
                (self.write.emit)([pair.left, pair.right], &mut self.write.eval)?;
            }
            Ok(())
        } else {
            self.emit_reordered_pairs(state.matched_pairs)
        }
    }
    /// Walk `p_rows` for one driver row, honoring `bitmap` and `StopOnFirst` short-circuiting.
    fn emit_partner_slice(
        self,
        plan: &EquijoinPlan<'_, S::Cursor<'cols>>,
        d_row: RowNumber,
        p_rows: &[RowNumber],
        bitmap: Option<&RowBitmap>,
        state: &mut DriverRunState,
    ) -> Result<(), OperatorFault> {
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
            if BandAttempt::from((self.read, &mut *self.write)).accept_partner_row(
                plan,
                &mut state.cur,
                p_row,
                &mut state.matched_pairs,
            )? == PartnerStep::Stop
            {
                break;
            }
        }
        Ok(())
    }
    /// Evaluate one driver row against `plan.probe`, emitting or buffering all accepted matches.
    fn visit_equijoin_driver(
        self,
        plan: &EquijoinPlan<'_, S::Cursor<'cols>>,
        driving_key: S::Cursor<'_>,
        step: DriverStep,
        match_buf: &mut Vec<RowNumber>,
        state: &mut DriverRunState,
    ) -> Result<(), OperatorFault> {
        let d_row = step.row;
        if step.filter == DriverFilter::CheckDriver && !plan.driver_checks.is_empty() {
            set_side(&mut state.cur, plan.driver_side, d_row);
            if self.read.compiler.predicate()(&plan.driver_checks, &mut self.write.eval)
                .evaluate(&state.cur)?
                != FlatVerdict::Holds
            {
                return Ok(());
            }
        }
        let first_match;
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
                let mut accept = |row| {
                    BandAttempt::from((self.read, &mut *self.write)).accept_partner_row(
                        plan,
                        &mut state.cur,
                        row,
                        &mut state.matched_pairs,
                    )
                };
                if let Some(p_slice) = filtered {
                    for &p_row in p_slice {
                        if partner_key.at(p_row) == key && accept(p_row)? == PartnerStep::Stop {
                            break;
                        }
                    }
                } else if let DirectSlice::Contiguous(slice) = partner_key.direct_slice() {
                    let limit = usize::from(*partner_len);
                    for (idx, &word) in slice.iter().take(limit).enumerate() {
                        if word == key {
                            let p_row = RowNumber::from(
                                u32::try_from(idx).map_err(|_ovf| OperatorFault::ShapeMismatch)?,
                            );
                            if accept(p_row)? == PartnerStep::Stop {
                                break;
                            }
                        }
                    }
                } else {
                    for p_row in RowNumbers::try_from(*partner_len)? {
                        if partner_key.at(p_row) == key && accept(p_row)? == PartnerStep::Stop {
                            break;
                        }
                    }
                }
                return Ok(());
            }
            PartnerProbe::TableIndex {
                partner_col,
                bitmap,
                mode,
            } => {
                let key = driving_key.at(d_row);
                if u64::from(key) == u64::MAX {
                    return Ok(());
                }
                let partner = self.source(plan.partner_side)?;
                match mode {
                    TableProbeMode::BorrowRows => (
                        TableRead::rows_of(partner, *partner_col, key).0,
                        bitmap.as_ref(),
                    ),
                    TableProbeMode::MatchPieces => {
                        if plan.stop == ProbeStop::StopOnFirst
                            && bitmap.is_none()
                            && plan.partner_checks.is_empty()
                            && plan.cross_checks.is_empty()
                        {
                            first_match = partner.find(*partner_col, key).next();
                            (first_match.as_slice(), None)
                        } else {
                            TableRead::matching(partner, *partner_col, key, match_buf);
                            (match_buf.as_slice(), bitmap.as_ref())
                        }
                    }
                }
            }
            PartnerProbe::LocalIndex { driver_cols, index } => {
                let Some(slice) = local_rows(
                    index,
                    hash_words(driver_cols.iter().map(|column| column.at(d_row)), None),
                ) else {
                    return Ok(());
                };
                (slice, None)
            }
            PartnerProbe::ScanPartner { .. } => return Ok(()),
        };
        self.emit_partner_slice(plan, d_row, p_rows, bitmap, state)
    }
    /// Drive the chosen `EquijoinPlan` and restore `(lhs, rhs)` encounter order when reversed.
    fn execute_equijoin_plan(
        self,
        plan: EquijoinPlan<'_, S::Cursor<'cols>>,
    ) -> Result<(), OperatorFault> {
        if let PartnerProbe::ScanPartner {
            driver_cols,
            partner_cols,
            filtered,
        } = plan.probe
        {
            let scan_plan = EquijoinPlan {
                probe: PartnerProbe::TableIndex {
                    partner_col: plan.driving_col,
                    bitmap: None,
                    mode: TableProbeMode::BorrowRows,
                },
                ..plan
            };
            return self.execute_scan_partner(scan_plan, &driver_cols, &partner_cols, filtered);
        }
        let driver_prefiltered = plan.driver_prefiltered;
        let plan = EquijoinPlan {
            driver_prefiltered: None,
            ..plan
        };
        let driver = self.source(plan.driver_side)?;
        let driving_key = driver.column(plan.driving_col);
        let mut match_buf: Vec<RowNumber> = Vec::new();
        let mut state = DriverRunState {
            matched_pairs: Vec::new(),
            cur: [RowNumber::from(0); 2],
        };
        if let Some(filtered) = driver_prefiltered {
            for d_row in filtered {
                BandAttempt::from((self.read, &mut *self.write)).visit_equijoin_driver(
                    &plan,
                    driving_key,
                    DriverStep {
                        row: d_row,
                        filter: DriverFilter::AlreadyFiltered,
                    },
                    &mut match_buf,
                    &mut state,
                )?;
            }
        } else {
            for d_row in RowNumbers::try_from(driver.rows())? {
                BandAttempt::from((self.read, &mut *self.write)).visit_equijoin_driver(
                    &plan,
                    driving_key,
                    DriverStep {
                        row: d_row,
                        filter: DriverFilter::CheckDriver,
                    },
                    &mut match_buf,
                    &mut state,
                )?;
            }
        }
        self.emit_reordered_pairs(state.matched_pairs)
    }
    /// Run a two-source Cartesian select after pushing single-source filters onto both sides.
    fn run_cartesian_pushed(
        self,
        split: &SplitPair<'_>,
        stop_on_first: Option<PairDirection>,
    ) -> Result<(), OperatorFault> {
        let left_preds = strip_bucketed(&split.left, BandSide::Left, self.read.ctx.bucketed[0]);
        let left_rows = BandAttempt::from((self.read, &mut *self.write))
            .collect_filtered_rows(BandSide::Left, &left_preds)?;
        if left_rows.is_empty() {
            return Ok(());
        }
        let right_preds = strip_bucketed(&split.right, BandSide::Right, self.read.ctx.bucketed[1]);
        let right_rows = BandAttempt::from((self.read, &mut *self.write))
            .collect_filtered_rows(BandSide::Right, &right_preds)?;
        if right_rows.is_empty() {
            return Ok(());
        }
        let filtered_cross: Vec<&Scalar>;
        let cross_slice = if self.read.ctx.phase == PairPhase::SingleFileClean {
            filtered_cross = split
                .cross
                .iter()
                .copied()
                .filter(|conj| cross_equality(conj).is_none_or(|eq| eq.kind != CellKind::File))
                .collect();
            filtered_cross.as_slice()
        } else {
            split.cross.as_slice()
        };
        let cross_checks = self.read.compiler.compile_checks(cross_slice);
        if stop_on_first == Some(PairDirection::Reversed) {
            for &r_row in &right_rows {
                for &l_row in &left_rows {
                    let pair = [l_row, r_row];
                    if cross_checks.is_empty()
                        || self.read.compiler.predicate()(&cross_checks, &mut self.write.eval)
                            .evaluate(&pair)?
                            == FlatVerdict::Holds
                    {
                        (self.write.emit)(pair, &mut self.write.eval)?;
                        break;
                    }
                }
            }
        } else {
            for &l_row in &left_rows {
                for &r_row in &right_rows {
                    let pair = [l_row, r_row];
                    if cross_checks.is_empty()
                        || self.read.compiler.predicate()(&cross_checks, &mut self.write.eval)
                            .evaluate(&pair)?
                            == FlatVerdict::Holds
                    {
                        (self.write.emit)(pair, &mut self.write.eval)?;
                        if stop_on_first.is_some() {
                            break;
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

impl<'scan, 'cols: 'read, 'read: 'scan, I: Instruments, S, E, F, P> BandPathsServicePort
    for BandPathsService<&'scan I, BandInputs<'scan, 'read, 'cols, S, P>, BandOutput<E, F>>
where
    S: TableRead + 'cols,
    P: FlatCompilerServicePort<'read, S::Cursor<'cols>>,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
    F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
{
    fn sorted(&mut self, request: BandRequest<'_>) -> Result<BandHandled, OperatorFault> {
        self.kit
            .measure_result(concat!(module_path!(), stringify!(::sorted)).into(), || {
                let BandRequest {
                    select,
                    probe: args_probe,
                } = request;
                let Some([lhs, rhs]) = self.read.inputs else {
                    return Ok(BandHandled::Fallback);
                };
                let Some(plan) = BandAttempt::from((&self.read, &mut self.write)).select_band_plan(
                    select,
                    args_probe,
                    self.read.ctx.phase,
                ) else {
                    return Ok(BandHandled::Fallback);
                };
                if usize::from(lhs.rows()) == 0 || usize::from(rhs.rows()) == 0 {
                    return Ok(BandHandled::Handled);
                }
                if conjunction(
                    plan.shape
                        .constants
                        .iter()
                        .map(|term| (self.write.eval)(term, &[RowNumber::from(0); 2])),
                )? != ConjunctVerdict::Holds
                {
                    return Ok(BandHandled::Handled);
                }
                let kept_bucket = match plan.shape.kept_side {
                    BandSide::Left => self.read.ctx.bucketed[0],
                    BandSide::Right => self.read.ctx.bucketed[1],
                };
                let probed_bucket = match plan.shape.probed_side {
                    BandSide::Left => self.read.ctx.bucketed[0],
                    BandSide::Right => self.read.ctx.bucketed[1],
                };
                let kept_filters =
                    strip_bucketed(&plan.shape.kept_filters, plan.shape.kept_side, kept_bucket);
                let kept_rows = BandAttempt::from((&self.read, &mut self.write))
                    .collect_filtered_rows(plan.shape.kept_side, &kept_filters)?;
                if kept_rows.is_empty() {
                    return Ok(BandHandled::Handled);
                }
                let probed_filters = strip_bucketed(
                    &plan.shape.probed_filters,
                    plan.shape.probed_side,
                    probed_bucket,
                );
                let probed_rows = BandAttempt::from((&self.read, &mut self.write))
                    .collect_filtered_rows(plan.shape.probed_side, &probed_filters)?;
                if probed_rows.is_empty() {
                    return Ok(BandHandled::Handled);
                }
                let index = BandAttempt::from((&self.read, &mut self.write))
                    .build_band_index(&probed_rows, &plan.shape)?;
                if index.layout.is_empty() {
                    return Ok(BandHandled::Handled);
                }
                let rest_checks = self.read.compiler.compile_checks(&plan.shape.rest);
                BandAttempt::from((&self.read, &mut self.write)).probe_band_rows(
                    select,
                    &plan,
                    &rest_checks,
                    &index,
                    &kept_rows,
                )?;
                Ok(BandHandled::Handled)
            })
    }
    fn pushed(&mut self, request: BandRequest<'_>) -> Result<BandHandled, OperatorFault> {
        self.kit
            .measure_result(concat!(module_path!(), stringify!(::pushed)).into(), || {
                if self.read.inputs.is_none() {
                    return Ok(BandHandled::Fallback);
                }
                let BandRequest {
                    select,
                    probe: args_probe,
                } = request;
                let Some(split) = split_pair(&select.condition) else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                if conjunction(
                    split
                        .constants
                        .iter()
                        .map(|term| (self.write.eval)(term, &[RowNumber::from(0); 2])),
                )? != ConjunctVerdict::Holds
                {
                    return Ok(BandHandled::Handled);
                }
                let stop_on_first = match args_probe {
                    ProbeMark::Probed(index) if usize::from(*index) == 0 => {
                        Some(PairDirection::Reversed)
                    }
                    ProbeMark::Probed(index) if usize::from(*index) == 1 => {
                        Some(PairDirection::Forward)
                    }
                    ProbeMark::Unmarked | ProbeMark::Filtered(_) | ProbeMark::Probed(_) => None,
                };
                match &select.candidates {
                    Candidates::Pair { left, right } => {
                        let file_only_in_single_file = matches!(
                            self.read.ctx.phase,
                            PairPhase::SingleFile | PairPhase::SingleFileClean
                        ) && split
                            .cross
                            .iter()
                            .filter_map(|conj| cross_equality(conj))
                            .all(|eq| eq.kind == CellKind::File);
                        if file_only_in_single_file {
                            BandAttempt::from((&self.read, &mut self.write))
                                .run_cartesian_pushed(&split, stop_on_first)
                        } else {
                            BandAttempt::from((&self.read, &mut self.write)).run_equijoin_pushed(
                                &split,
                                EquijoinKeys {
                                    left: *left,
                                    right: *right,
                                },
                                stop_on_first,
                            )
                        }
                    }
                    Candidates::All | Candidates::Literal { .. } | Candidates::Member { .. } => {
                        BandAttempt::from((&self.read, &mut self.write))
                            .run_cartesian_pushed(&split, stop_on_first)
                    }
                }?;
                Ok(BandHandled::Handled)
            })
    }
}

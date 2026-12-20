//! Predicate classification and projection for two-source scans.
use super::super::types::{
    BandPlacement, BandSlot, BestCandidate, CandidateKind, CandidateScore, CrossEquality,
    DomainTier, IndexedCandidate, KeyMatchKind, ProbedAccess,
};
use crate::compare::collections::functions::interface::FunctionKind;
use crate::compare::types::{Comparator, Scalar};
use crate::kernels::concepts::band::schema::{
    BandBound, BandDomain, BandEq, BandShape, BandSide, PairPhase, SplitPair,
};
use crate::kernels::concepts::flat_eval::schema::EmptySymbols;
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::concepts::select_execution::schema::{
    ColumnPredicate, Conjuncts, EmptyFilter, ScoredCandidate, SourcePredicate,
};
use crate::operator_catalog::concepts::select_execution::schema::{
    ColumnWordsMatch, Fallibility, SourceMask,
};
use crate::steps::types::SourceOrdinal;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, Count};
use ryo_tree::tree_read::types::Presence;
use std::borrow::Cow;

/// Opposite side of a two-source select.
const fn side_opposite(side: BandSide) -> BandSide {
    match side {
        BandSide::Left => BandSide::Right,
        BandSide::Right => BandSide::Left,
    }
}

/// Source ordinal corresponding to `side`.
pub(super) fn side_ordinal(side: BandSide) -> SourceOrdinal {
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

/// Check whether any projection expression references `side`.
pub(super) fn values_use_source(values: &[Scalar], side: BandSide) -> ProbedAccess {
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

/// Zero-allocation recursive check for any top-level inequality conjunct eligible for sorted-band.
pub(super) fn has_band_inequality(expr: &Scalar) -> Presence {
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
pub(super) fn split_pair(condition: &Scalar) -> Option<SplitPair<'_>> {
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
        // Symbol equality needs spelling-aware comparison, including in sorted bands.
        if norm_op == Comparator::Equal
            && col_kind != CellKind::Symbol
            && scalar_kind(kept_expr) == Some(col_kind)
        {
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

/// Decompose a two-source select condition for sorted-band execution, eliding redundant
/// `CellKind::File` equalities when running in `PairPhase::SingleFileClean`.
pub(super) fn classify_band_for_phase(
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
pub(super) fn best_single_candidate(
    preds: &[&Scalar],
    side: BandSide,
    empty: EmptySymbols,
) -> Option<IndexedCandidate> {
    let source_ordinal = side_ordinal(side);
    let mut best: Option<BestCandidate> = None;
    for (idx, pred) in preds.iter().enumerate() {
        let Some(scored) = Option::<ScoredCandidate>::from(SourcePredicate(
            pred,
            source_ordinal,
            EmptyFilter::Words(empty),
        )) else {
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
pub(super) fn strip_bucketed<'b, 'a>(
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
pub(super) fn cross_equality(conjunct: &Scalar) -> Option<CrossEquality> {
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

/// Prefer an authored exact key. A symbol-only join needs a worker-local index
/// that can account for empty aliases in the active dictionary.
pub(super) fn join_key(
    cross: &[&Scalar],
    candidates: &Candidates,
    phase: PairPhase,
) -> Option<CrossEquality> {
    let mut symbol = None;
    for eq in cross.iter().filter_map(|term| cross_equality(term)) {
        if eq.kind == CellKind::Symbol {
            symbol = Some(eq);
            continue;
        }
        if (eq.kind != CellKind::File || phase == PairPhase::CrossFile)
            && matches!(candidates, Candidates::Pair {left, right} if *left == eq.left && *right == eq.right)
        {
            return Some(eq);
        }
    }
    symbol
}

/// Only exact word equalities may participate in composite hash keys.
pub(super) fn non_file_equalities(cross: &[&Scalar]) -> Vec<CrossEquality> {
    let mut pairs = Vec::new();
    for &conj in cross {
        if let Some(eq) = cross_equality(conj)
            && !matches!(eq.kind, CellKind::File | CellKind::Symbol)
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
pub(super) fn residual_cross_preds<'a>(
    cross: &[&'a Scalar],
    keys: CrossEquality,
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

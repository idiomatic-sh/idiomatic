//! Plan candidate access and recognize closure-seeded selections.
use super::interface::SelectExecutionServicePort;
use super::schema::{
    ColumnPredicate, ColumnWordsMatch, Conjuncts, Fallibility, KeyPriority, ProjectionKey,
    ScoredCandidate, SeedJoin, SeedProjection, SourceMask, SourcePredicate,
};
use crate::compare::schema::WorkerFork;
use crate::compare::types::BuiltScalar;
use crate::compare::types::{
    BoundComparison, Comparator, Function, LiteralWord, Membership, Scalar,
};
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::{CountMark, ProbeMark};
use crate::operator_catalog::collections::operators::select::types::{
    BucketConstraint, Candidates, CrossEqualityKey, ProjectedColumn, SelectPlan, Selection,
    SourceBucketHint,
};
use crate::run::types::ColumnMask;
use crate::steps::types::SourceOrdinal;
use instrumentation::Instruments;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, Count};
use std::sync::Arc;

/// The two sides of one equality against the closure.
struct SeedEquality {
    /// Column read from a driving row.
    driver: ColumnNumber,
    /// Source or destination endpoint in the closure.
    closure: ColumnNumber,
}

/// Two literal column operands compare by their stored words only when their kinds agree.
fn equality_columns(predicate: &Scalar) -> Option<SeedEquality> {
    if !matches!(predicate, Scalar::Compare(Comparator::Equal, _, _)) {
        return None;
    }
    match candidates(predicate, 2.into()) {
        Candidates::Pair { left, right } => Some(SeedEquality {
            driver: left,
            closure: right,
        }),
        Candidates::All | Candidates::Literal { .. } | Candidates::Member { .. } => None,
    }
}

/// Relative selectivity priority of a cell domain for equality and join keys (`File` is lowest).
const fn key_priority(kind: CellKind) -> KeyPriority {
    KeyPriority(match kind {
        CellKind::Node => 5,
        CellKind::Span => 4,
        CellKind::Symbol => 3,
        CellKind::Number => 2,
        CellKind::Flag => 1,
        CellKind::File => 0,
    })
}

/// Extract the exact allowed literal words if `expr` constrains `(source, column)` to literal symbols.
fn column_member_words(
    expr: &Scalar,
    source_ordinal: SourceOrdinal,
    column: ColumnNumber,
    out: &mut Vec<LiteralWord>,
) -> ColumnWordsMatch {
    match expr {
        Scalar::Or(left, right) => {
            if column_member_words(left, source_ordinal, column, out) == ColumnWordsMatch::Matched
                && column_member_words(right, source_ordinal, column, out)
                    == ColumnWordsMatch::Matched
            {
                ColumnWordsMatch::Matched
            } else {
                ColumnWordsMatch::Unmatched
            }
        }
        Scalar::Compare(Comparator::Equal, lhs, rhs) => {
            for (first, second) in [(lhs.as_ref(), rhs.as_ref()), (rhs.as_ref(), lhs.as_ref())] {
                if let (
                    Scalar::Column(src, col, CellKind::Symbol),
                    Scalar::Value(CellKind::Symbol, key),
                ) = (first, second)
                    && *src == source_ordinal
                    && *col == column
                    && u64::from(*key) != u64::MAX
                {
                    out.push(LiteralWord(u64::from(*key)));
                    return ColumnWordsMatch::Matched;
                }
            }
            ColumnWordsMatch::Unmatched
        }
        Scalar::MemberSet(left, CellKind::Symbol, set, Membership::Inside) => {
            if let Scalar::Column(src, col, CellKind::Symbol) = left.as_ref()
                && *src == source_ordinal
                && *col == column
            {
                out.extend_from_slice(&set.words);
                return ColumnWordsMatch::Matched;
            }
            ColumnWordsMatch::Unmatched
        }
        Scalar::Member(left, items, Membership::Inside) => {
            if let Scalar::Column(src, col, CellKind::Symbol) = left.as_ref()
                && *src == source_ordinal
                && *col == column
            {
                for item in items {
                    let Scalar::Value(CellKind::Symbol, key) = item else {
                        return ColumnWordsMatch::Unmatched;
                    };
                    if u64::from(*key) != u64::MAX {
                        out.push(LiteralWord(u64::from(*key)));
                    }
                }
                return ColumnWordsMatch::Matched;
            }
            ColumnWordsMatch::Unmatched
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
        | Scalar::Call(..) => ColumnWordsMatch::Unmatched,
    }
}

/// Extract `(column, kind)` and all allowed literal words from a homogeneous `Scalar::Or` chain.
fn or_candidate(expr: &Scalar, source_ordinal: SourceOrdinal) -> Option<ScoredCandidate> {
    let mut stack = vec![expr];
    let mut target: Option<(ColumnNumber, CellKind)> = None;
    let mut words = Vec::new();
    while let Some(current) = stack.pop() {
        match current {
            Scalar::Or(left, right) => {
                stack.push(right);
                stack.push(left);
            }
            leaf @ (Scalar::Column(..)
            | Scalar::Value(..)
            | Scalar::Compare(..)
            | Scalar::And(..)
            | Scalar::Not(_)
            | Scalar::Member(..)
            | Scalar::MemberSet(..)
            | Scalar::Test(..)
            | Scalar::RejectedPattern(..)
            | Scalar::Call(..)) => {
                let scored =
                    Option::<ScoredCandidate>::from(SourcePredicate(leaf, source_ordinal))?;
                let (col, kind) = match leaf {
                    Scalar::Compare(Comparator::Equal, lhs, rhs) => {
                        match (lhs.as_ref(), rhs.as_ref()) {
                            (Scalar::Column(src, column, kind), Scalar::Value(..))
                            | (Scalar::Value(..), Scalar::Column(src, column, kind))
                                if *src == source_ordinal =>
                            {
                                (*column, *kind)
                            }
                            _ => return None,
                        }
                    }
                    Scalar::MemberSet(left, _, _, Membership::Inside)
                    | Scalar::Member(left, _, Membership::Inside) => {
                        let Scalar::Column(src, column, kind) = left.as_ref() else {
                            return None;
                        };
                        if *src != source_ordinal {
                            return None;
                        }
                        (*column, *kind)
                    }
                    Scalar::Column(..)
                    | Scalar::Value(..)
                    | Scalar::Compare(..)
                    | Scalar::And(..)
                    | Scalar::Or(..)
                    | Scalar::Not(_)
                    | Scalar::Member(..)
                    | Scalar::MemberSet(..)
                    | Scalar::Test(..)
                    | Scalar::RejectedPattern(..)
                    | Scalar::Call(..) => return None,
                };
                if let Some((prev_col, prev_kind)) = target {
                    if prev_col != col || prev_kind != kind {
                        return None;
                    }
                } else {
                    target = Some((col, kind));
                }
                match scored.candidate {
                    Candidates::Literal { key, .. } => {
                        words.push(LiteralWord(u64::from(key)));
                    }
                    Candidates::Member { keys, .. } => {
                        words.extend_from_slice(&keys);
                    }
                    Candidates::All | Candidates::Pair { .. } => return None,
                }
            }
        }
    }
    let (column, col_kind) = target?;
    words.sort_unstable();
    words.dedup();
    let priority = key_priority(col_kind);
    Some(ScoredCandidate {
        priority,
        candidate: match words.as_slice() {
            [only] => Candidates::Literal {
                column,
                key: only.0.into(),
            },
            _ => Candidates::Member {
                column,
                keys: words.into(),
            },
        },
    })
}

/// Pick one candidate source when compiling a selection.
#[derive(Clone)]
pub(super) struct SelectExecutionService<I> {
    /// Record the chosen source alongside the worker's access policy.
    kit: I,
}

impl<I: Instruments> SelectExecutionService<I> {
    /// Observe planning with the recorder selected by the caller.
    pub(super) fn new(kit: I) -> Self {
        Self { kit }
    }
}

impl<I: Instruments> SelectExecutionServicePort for SelectExecutionService<I> {
    fn plan_candidates(&self, condition: &Scalar, sources: Count) -> Candidates {
        let kit = &self.kit;
        let point = concat!(module_path!(), stringify!(::plan_candidates)).into();
        let start = kit.enter(point);
        let answer = candidates(condition, sources);
        let outcome = match &answer {
            Candidates::All => stringify!(All),
            Candidates::Literal { .. } => stringify!(Literal),
            Candidates::Member { .. } => stringify!(Member),
            Candidates::Pair { .. } => stringify!(Pair),
        };
        kit.outcome(point, outcome.into());
        kit.leave(start, &[]);
        answer
    }
}

/// Choose the highest-selectivity row source across ALL top-level `Scalar::And` conjuncts.
fn candidates(condition: &Scalar, sources: Count) -> Candidates {
    let Conjuncts(conjuncts) = Conjuncts::from(condition);
    match usize::from(sources) {
        1 => {
            let mut best: Option<((u8, u8, u8, usize), Candidates)> = None;
            for conjunct in conjuncts {
                let Some(scored) =
                    Option::<ScoredCandidate>::from(SourcePredicate(conjunct, 0.into()))
                else {
                    continue;
                };
                // Prefer non-File keys first, then Literal over Member, then higher CellKind priority, then fewer Member keys.
                let (non_file, is_literal, inv_len) = match &scored.candidate {
                    Candidates::Literal { .. } => {
                        (u8::from(scored.priority.0 > 0), 1_u8, usize::MAX)
                    }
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
            best.map_or(Candidates::All, |(_, candidate)| candidate)
        }
        2 => {
            let mut best: Option<(KeyPriority, ColumnNumber, ColumnNumber)> = None;
            for conjunct in conjuncts {
                let Scalar::Compare(Comparator::Equal, lhs, rhs) = conjunct else {
                    continue;
                };
                for (first, second) in [(lhs.as_ref(), rhs.as_ref()), (rhs.as_ref(), lhs.as_ref())]
                {
                    if let (
                        Scalar::Column(lsrc, left, left_kind),
                        Scalar::Column(rsrc, right, right_kind),
                    ) = (first, second)
                        && usize::from(*lsrc) == 0
                        && usize::from(*rsrc) == 1
                        && left_kind == right_kind
                    {
                        let priority = key_priority(*left_kind);
                        if best.is_none_or(|(prev, _, _)| priority > prev) {
                            best = Some((priority, *left, *right));
                        }
                    }
                }
            }
            best.map_or(Candidates::All, |(_, left, right)| Candidates::Pair {
                left,
                right,
            })
        }
        _ => Candidates::All,
    }
}

impl<'a> From<SeedJoin<'a, '_>> for Option<SeedProjection<'a>> {
    fn from(SeedJoin(step, arguments): SeedJoin<'a, '_>) -> Self {
        let BoundOperation::Select(selection) = &step.0.data else {
            return None;
        };
        if !matches!(arguments.probe, ProbeMark::Unmarked)
            || !matches!(arguments.count, CountMark::Unmarked)
            || !selection
                .values
                .iter()
                .all(|value| matches!(value, Scalar::Column(..)))
        {
            return None;
        }
        let (key, residual) = if let Scalar::And(first, second) = &selection.condition {
            let one = equality_columns(first)?;
            let two = equality_columns(second)?;
            match (u32::from(one.closure), u32::from(two.closure)) {
                (0, 1) => (one.driver, Some(two.driver)),
                (1, 0) => (two.driver, Some(one.driver)),
                _ => return None,
            }
        } else {
            let pair = equality_columns(&selection.condition)?;
            if u32::from(pair.closure) != 0 {
                return None;
            }
            (pair.driver, None)
        };
        Some(SeedProjection {
            key,
            residual,
            terms: &selection.values,
        })
    }
}

impl<'a> From<&'a Selection> for Option<&'a BoundComparison> {
    fn from(selection: &'a Selection) -> Self {
        Self::from(&selection.condition).or_else(|| selection.values.iter().find_map(Self::from))
    }
}

/// Fork the resolved expressions while dropping references to another worker's answer slots.
impl From<WorkerFork<'_, Selection>> for Selection {
    fn from(WorkerFork(selection): WorkerFork<'_, Selection>) -> Self {
        Selection {
            admission: selection.admission.clone(),
            candidates: selection.candidates.clone(),
            multiplicity: selection.multiplicity,
            condition: BuiltScalar::from(WorkerFork(&selection.condition)).0,
            values: selection
                .values
                .iter()
                .map(|value| BuiltScalar::from(WorkerFork(value)).0)
                .collect(),
            plan: Arc::clone(&selection.plan),
        }
    }
}

impl From<ProjectionKey<'_>> for Option<ProjectedColumn> {
    fn from(ProjectionKey(selection, column): ProjectionKey<'_>) -> Self {
        if !selection
            .values
            .iter()
            .all(|value| matches!(value, Scalar::Column(..)))
        {
            return None;
        }
        let Ok(index) = usize::try_from(u32::from(column)) else {
            return None;
        };
        Self::from(selection.values.get(index)?)
    }
}

/// Collect left-to-right conjunction leaves into a single buffer.
fn collect_conjuncts<'a>(term: &'a Scalar, out: &mut Vec<&'a Scalar>) {
    match term {
        Scalar::And(left, right) => {
            collect_conjuncts(left, out);
            collect_conjuncts(right, out);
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
        | Scalar::Call(..) => out.push(term),
    }
}
impl<'a> From<&'a Scalar> for Conjuncts<'a> {
    fn from(term: &'a Scalar) -> Self {
        let mut out = Vec::new();
        collect_conjuncts(term, &mut out);
        Self(out)
    }
}

impl From<&Scalar> for Option<SourceMask> {
    fn from(term: &Scalar) -> Self {
        match term {
            Scalar::Column(source, _, _) => {
                let idx = usize::from(*source);
                (idx < 64).then(|| SourceMask(1_u64 << idx))
            }
            Scalar::Value(..) => Some(SourceMask(0)),
            Scalar::Compare(_, left, right)
            | Scalar::And(left, right)
            | Scalar::Or(left, right) => Some(SourceMask(
                Self::from(left.as_ref())?.0 | Self::from(right.as_ref())?.0,
            )),
            Scalar::Not(inner) | Scalar::Test(_, inner, _) | Scalar::MemberSet(inner, ..) => {
                Self::from(inner.as_ref())
            }
            Scalar::Member(inner, items, _) => {
                let mut mask = Self::from(inner.as_ref())?.0;
                for item in items {
                    mask |= Self::from(item)?.0;
                }
                Some(SourceMask(mask))
            }
            Scalar::Call(_, items) | Scalar::RejectedPattern(_, _, items) => {
                let mut mask = 0_u64;
                for item in items {
                    mask |= Self::from(item)?.0;
                }
                Some(SourceMask(mask))
            }
        }
    }
}
impl From<&Scalar> for Fallibility {
    fn from(term: &Scalar) -> Self {
        let fallible = match term {
            Scalar::RejectedPattern(..) => true,
            Scalar::Call(function, items) => {
                *function == Function::Matches
                    || items
                        .iter()
                        .any(|item| Self::from(item) == Fallibility::Fallible)
            }
            Scalar::Compare(_, left, right)
            | Scalar::And(left, right)
            | Scalar::Or(left, right) => {
                Self::from(left.as_ref()) == Fallibility::Fallible
                    || Self::from(right.as_ref()) == Fallibility::Fallible
            }
            Scalar::Not(inner) | Scalar::Test(_, inner, _) | Scalar::MemberSet(inner, ..) => {
                Self::from(inner.as_ref()) == Fallibility::Fallible
            }
            Scalar::Member(inner, items, _) => {
                Self::from(inner.as_ref()) == Fallibility::Fallible
                    || items
                        .iter()
                        .any(|item| Self::from(item) == Fallibility::Fallible)
            }
            Scalar::Column(..) | Scalar::Value(..) => false,
        };
        if fallible {
            Fallibility::Fallible
        } else {
            Fallibility::Pure
        }
    }
}
impl From<ColumnPredicate<'_>> for ColumnWordsMatch {
    fn from(ColumnPredicate(term, source_ordinal, column): ColumnPredicate<'_>) -> Self {
        let mut scratch = Vec::new();
        column_member_words(term, source_ordinal, column, &mut scratch)
    }
}
impl From<SourcePredicate<'_>> for Option<ScoredCandidate> {
    fn from(SourcePredicate(term, source_ordinal): SourcePredicate<'_>) -> Self {
        match term {
            Scalar::Or(..) => or_candidate(term, source_ordinal),
            Scalar::Compare(Comparator::Equal, lhs, rhs) => {
                for (first, second) in [(lhs.as_ref(), rhs.as_ref()), (rhs.as_ref(), lhs.as_ref())]
                {
                    if let (Scalar::Column(src, column, col_kind), Scalar::Value(val_kind, key)) =
                        (first, second)
                        && *src == source_ordinal
                        && col_kind == val_kind
                        && u64::from(*key) != u64::MAX
                    {
                        return Some(ScoredCandidate {
                            priority: key_priority(*col_kind),
                            candidate: Candidates::Literal {
                                column: *column,
                                key: *key,
                            },
                        });
                    }
                }
                None
            }
            Scalar::MemberSet(left, val_kind, set, Membership::Inside) => {
                if let Scalar::Column(src, column, col_kind) = left.as_ref()
                    && *src == source_ordinal
                    && col_kind == val_kind
                {
                    let priority = key_priority(*col_kind);
                    return Some(ScoredCandidate {
                        priority,
                        candidate: match set.words.as_ref() {
                            [only] => Candidates::Literal {
                                column: *column,
                                key: only.0.into(),
                            },
                            _ => Candidates::Member {
                                column: *column,
                                keys: Arc::clone(&set.words),
                            },
                        },
                    });
                }
                None
            }
            Scalar::Member(left, items, Membership::Inside) => {
                if let Scalar::Column(src, column, col_kind) = left.as_ref()
                    && *src == source_ordinal
                {
                    let mut words = Vec::with_capacity(items.len());
                    for item in items {
                        let Scalar::Value(val_kind, key) = item else {
                            return None;
                        };
                        if val_kind != col_kind {
                            return None;
                        }
                        if u64::from(*key) != u64::MAX {
                            words.push(LiteralWord(u64::from(*key)));
                        }
                    }
                    words.sort_unstable();
                    words.dedup();
                    let priority = key_priority(*col_kind);
                    return Some(ScoredCandidate {
                        priority,
                        candidate: match words.as_slice() {
                            [only] => Candidates::Literal {
                                column: *column,
                                key: only.0.into(),
                            },
                            _ => Candidates::Member {
                                column: *column,
                                keys: words.into(),
                            },
                        },
                    });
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
}
impl From<&Scalar> for Option<ProjectedColumn> {
    fn from(term: &Scalar) -> Self {
        if let Scalar::Column(source, column, _) = term {
            Some(ProjectedColumn {
                source: *source,
                column: *column,
            })
        } else {
            None
        }
    }
}
impl From<ColumnPredicate<'_>> for Option<Vec<LiteralWord>> {
    fn from(ColumnPredicate(term, source_ordinal, column): ColumnPredicate<'_>) -> Self {
        let mut allowed: Option<Vec<LiteralWord>> = None;
        let mut scratch = Vec::new();
        let Conjuncts(conjuncts) = Conjuncts::from(term);
        for conjunct in conjuncts {
            scratch.clear();
            if column_member_words(conjunct, source_ordinal, column, &mut scratch)
                != ColumnWordsMatch::Matched
            {
                continue;
            }
            scratch.sort_unstable();
            scratch.dedup();
            if let Some(current) = &mut allowed {
                current.retain(|word| scratch.binary_search(word).is_ok());
            } else {
                allowed = Some(scratch.clone());
            }
        }
        allowed
    }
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
        Scalar::Compare(_, left, right)
        | Scalar::And(left, right)
        | Scalar::Or(left, right) => {
            mark_used_columns(left, used);
            mark_used_columns(right, used);
        }
        Scalar::Not(inner)
        | Scalar::MemberSet(inner, ..)
        | Scalar::Test(_, inner, _) => {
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

impl From<(&Scalar, &[Scalar])> for SelectPlan {
    fn from((condition, values): (&Scalar, &[Scalar])) -> Self {
        let fallibility = Fallibility::from(condition);
        let mut used_columns = [ColumnMask::EMPTY; 2];
        mark_used_columns(condition, &mut used_columns);
        for expr in values {
            mark_used_columns(expr, &mut used_columns);
        }
        let Conjuncts(conjuncts) = Conjuncts::from(condition);
        let mut source_bucket_hints = [SourceBucketHint::Absent; 2];
        let mut cross_equalities = Vec::new();
        let mut seen_cols: Vec<(SourceOrdinal, ColumnNumber)> = Vec::new();
        for conjunct in &conjuncts {
            for (idx, hint) in source_bucket_hints.iter_mut().enumerate() {
                if *hint == SourceBucketHint::Absent
                    && Option::<ScoredCandidate>::from(SourcePredicate(conjunct, idx.into()))
                        .is_some()
                {
                    *hint = SourceBucketHint::Present;
                }
            }
            if let Scalar::Compare(Comparator::Equal, left, right) = *conjunct {
                match (left.as_ref(), right.as_ref()) {
                    (Scalar::Column(ls, lc, lk), Scalar::Column(rs, rc, rk)) if lk == rk => {
                        if usize::from(*ls) == 0 && usize::from(*rs) == 1 {
                            cross_equalities.push(CrossEqualityKey {
                                left: *lc,
                                right: *rc,
                                kind: *lk,
                            });
                        } else if usize::from(*ls) == 1 && usize::from(*rs) == 0 {
                            cross_equalities.push(CrossEqualityKey {
                                left: *rc,
                                right: *lc,
                                kind: *lk,
                            });
                        } else {
                            // Self-join or source ordinal > 1.
                        }
                    }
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
            | Scalar::MemberSet(subject, _, _, Membership::Inside) = *conjunct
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
        Self {
            fallibility,
            used_columns,
            bucket_constraints: bucket_constraints.into_boxed_slice(),
            cross_equalities: cross_equalities.into_boxed_slice(),
            source_bucket_hints,
        }
    }
}

#[cfg(test)]
impl Default for SelectPlan {
    fn default() -> Self {
        Self {
            fallibility: Fallibility::Pure,
            used_columns: [ColumnMask::ALL; 2],
            bucket_constraints: Box::new([]),
            cross_equalities: Box::new([]),
            source_bucket_hints: [SourceBucketHint::Absent; 2],
        }
    }
}

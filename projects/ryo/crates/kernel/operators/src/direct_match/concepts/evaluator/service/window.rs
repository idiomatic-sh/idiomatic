//! Pure window-aggregate, file-preorder stream, and row-classification helpers for `evaluator`.

use super::super::types::{
    EvalInt, EvalReject, FactEntry, FactRow, PriorBest, Scalar, WindowValue,
};
use super::condition;
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::{
    CompiledClause, CompiledCondition, CompiledOrGroup, FileContext, SourceBytes, StructuralHit,
};
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::{Count, Flag, Offset};
use ryo_plan::pattern_plan::types::{MatchValue, Series};
use std::cmp::Ordering;
use std::collections::BTreeSet;

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct StreamBytes(Box<[u8]>);

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) enum StreamKey {
    Number(EvalInt),
    Bytes(StreamBytes),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct PreorderKey {
    start: Offset,
    inv_end: Offset,
}

pub(super) enum GroupWinResult<'a> {
    Int(WindowValue<'a>),
    Scalars {
        cond: &'a CompiledCondition,
        values: Vec<Result<Scalar<'static>, EvalReject>>,
    },
}

pub(super) enum StreamSlotState<'a> {
    First {
        value: Result<Scalar<'static>, EvalReject>,
    },
    Prev {
        inner: &'a MatchValue,
        expr_regexes: &'a [CompiledRegex],
        rx_offset: Count,
        prev: Result<Scalar<'static>, EvalReject>,
    },
    PriorCount {
        inner: &'a MatchValue,
        expr_regexes: &'a [CompiledRegex],
        rx_offset: Count,
        seen: FxHashMap<StreamKey, EvalInt>,
    },
    TotalCount {
        inner: &'a MatchValue,
        expr_regexes: &'a [CompiledRegex],
        rx_offset: Count,
        totals: FxHashMap<StreamKey, EvalInt>,
    },
}

#[derive(Clone, Copy)]
pub(super) struct CondSlotRange {
    pub(super) start: Count,
    pub(super) end: Count,
}

#[derive(Clone, Copy)]
pub(super) struct StreamEnv<'a> {
    pub(super) file: FileContext<'a>,
    pub(super) src: SourceBytes<'a>,
    pub(super) starts: &'a [Count],
}

pub(super) fn has_group_window_expr(v: &MatchValue) -> Flag {
    match v {
        MatchValue::Maximum(_) | MatchValue::DistinctCount(_) => Flag::Raised,
        MatchValue::StripPrefix(i, _)
        | MatchValue::StripSuffix(i, _)
        | MatchValue::Lower(i)
        | MatchValue::NaturalKey(i)
        | MatchValue::CharLen(i)
        | MatchValue::CountMatches(i, _)
        | MatchValue::DistinctMatches(i, _)
        | MatchValue::FirstInFile(i)
        | MatchValue::PrevInFile(i)
        | MatchValue::PriorCountInFile(i)
        | MatchValue::CountInFile(i) => has_group_window_expr(i),
        MatchValue::Tuple(items) => {
            if items.iter().any(|it| has_group_window_expr(it) == Flag::Raised) {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        MatchValue::Concat(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            if has_group_window_expr(a) == Flag::Raised {
                Flag::Raised
            } else {
                has_group_window_expr(b)
            }
        }
        _ => Flag::Lowered,
    }
}

pub(super) fn has_file_stream_expr(v: &MatchValue) -> Flag {
    match v {
        MatchValue::FirstInFile(_)
        | MatchValue::PrevInFile(_)
        | MatchValue::PriorCountInFile(_)
        | MatchValue::CountInFile(_) => Flag::Raised,
        MatchValue::StripPrefix(i, _)
        | MatchValue::StripSuffix(i, _)
        | MatchValue::Lower(i)
        | MatchValue::NaturalKey(i)
        | MatchValue::CharLen(i)
        | MatchValue::CountMatches(i, _)
        | MatchValue::DistinctMatches(i, _) => has_file_stream_expr(i),
        MatchValue::Tuple(items) => {
            if items.iter().any(|it| has_file_stream_expr(it) == Flag::Raised) {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        MatchValue::Concat(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            if has_file_stream_expr(a) == Flag::Raised {
                Flag::Raised
            } else {
                has_file_stream_expr(b)
            }
        }
        _ => Flag::Lowered,
    }
}

pub(super) fn cond_has_file_stream(c: &CompiledCondition) -> Flag {
    if has_file_stream_expr(&c.condition.left) == Flag::Raised
        || has_file_stream_expr(&c.condition.right) == Flag::Raised
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

pub(super) fn cond_has_group_win(c: &CompiledCondition) -> Flag {
    if has_group_window_expr(&c.condition.left) == Flag::Raised
        || has_group_window_expr(&c.condition.right) == Flag::Raised
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

pub(super) fn or_group_has_file_stream(og: &CompiledOrGroup) -> Flag {
    if og.0.iter().any(|br| br.iter().any(|c| cond_has_file_stream(c) == Flag::Raised)) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

pub(super) fn clause_has_file_stream(clause: &CompiledClause) -> Flag {
    if clause.conditions.iter().any(|c| cond_has_file_stream(c) == Flag::Raised)
        || clause.or_groups.iter().any(|og| or_group_has_file_stream(og) == Flag::Raised)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

pub(super) fn clause_has_group_win(clause: &CompiledClause) -> Flag {
    if clause.conditions.iter().any(|c| cond_has_group_win(c) == Flag::Raised) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

#[inline]
pub(super) fn is_simple_clause(clause: &CompiledClause) -> Flag {
    let simple = clause.has_window == Flag::Lowered
        && !clause.conditions.iter().any(|c| {
            matches!(c.condition.right, MatchValue::Path(_))
                || c.reads.iter().any(|r| condition::is_collection_prop(r.property) == Flag::Raised)
        });
    if simple { Flag::Raised } else { Flag::Lowered }
}

pub(super) fn sort_cfg_hits_first<N>(clauses: &[CompiledClause], hits: &mut [StructuralHit<N>]) {
    if hits.iter().any(|h| clauses.get(h.clause.0).is_some_and(|c| c.needs_cfg == Flag::Raised)) {
        hits.sort_by_key(|h| {
            u8::from(clauses.get(h.clause.0).is_none_or(|c| c.needs_cfg == Flag::Lowered))
        });
    }
}

pub(super) fn eval_series<N: Copy>(s: &Series, rows: &[FactRow<N>]) -> Result<Vec<EvalInt>, EvalReject> {
    match s {
        Series::Start(sl) => rows.iter().map(|r| {
            r.bindings.iter().find(|b| b.slot == *sl).map(|x| EvalInt(i64::from(x.start.0))).ok_or(EvalReject::Undefined)
        }).collect(),
        Series::Column(sl, pr) => rows.iter().map(|r| match r.facts.iter().find(|f| f.slot == *sl && f.prop == *pr) {
            Some(FactEntry { val: SyntaxValue::Number(n), .. }) => Ok(EvalInt(i64::from(*n))),
            _ => Err(EvalReject::Undefined),
        }).collect(),
        Series::Difference(l, r) => eval_series(l, rows)?.into_iter().zip(eval_series(r, rows)?)
            .map(|(a, b)| a.0.checked_sub(b.0).map(EvalInt).ok_or(EvalReject::Undefined))
            .collect(),
        Series::PriorMax(vs, ks) => {
            let mut out = eval_series(vs, rows)?;
            let mut ord: Vec<_> = eval_series(ks, rows)?.into_iter().zip(out.iter_mut()).collect();
            ord.sort_by_key(|(k, _)| *k);
            let mut best = PriorBest::Unset;
            for (_, v) in ord {
                let cur = *v;
                let prev = match best { PriorBest::Unset => cur, PriorBest::Max(m) => m };
                *v = prev;
                best = PriorBest::Max(if cur.cmp(&prev) == Ordering::Greater { cur } else { prev });
            }
            Ok(out)
        }
        Series::Value(_) => Err(EvalReject::Undefined),
    }
}

pub(super) fn eval_win<N: Copy>(
    e: &MatchValue,
    rows: &[FactRow<N>],
) -> Result<EvalInt, EvalReject> {
    match e {
        MatchValue::Maximum(s) => eval_series(s, rows)?.into_iter().max().ok_or(EvalReject::Undefined),
        MatchValue::DistinctCount(s) => {
            let count = eval_series(s, rows)?.into_iter().collect::<BTreeSet<_>>().len();
            let n = i64::try_from(count).map_err(|_| EvalReject::Undefined)?;
            Ok(EvalInt(n))
        }
        MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => eval_win(
            if condition::has_window_expr(a) == Flag::Raised { a } else { b },
            rows,
        ),
        _ => Err(EvalReject::Undefined),
    }
}

pub(super) fn scalar_to_stream_key(val: Scalar<'static>) -> Result<StreamKey, EvalReject> {
    match val {
        Scalar::Number(n) => Ok(StreamKey::Number(n)),
        Scalar::Bytes(b) => Ok(StreamKey::Bytes(StreamBytes(b.0.into_owned().into_boxed_slice()))),
        Scalar::Expression(_) | Scalar::Float(..) => Err(EvalReject::Undefined),
    }
}

fn series_uses_value(s: &Series) -> Flag {
    match s {
        Series::Value(_) => Flag::Raised,
        Series::Difference(a, b) | Series::PriorMax(a, b) => {
            if series_uses_value(a) == Flag::Raised { Flag::Raised } else { series_uses_value(b) }
        }
        Series::Start(_) | Series::Column(..) => Flag::Lowered,
    }
}

pub(super) fn is_classic_int_window(v: &MatchValue) -> Flag {
    match v {
        MatchValue::Maximum(s) | MatchValue::DistinctCount(s) => {
            if series_uses_value(s) == Flag::Lowered { Flag::Raised } else { Flag::Lowered }
        }
        MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            let la = has_group_window_expr(a) == Flag::Raised;
            let lb = has_group_window_expr(b) == Flag::Raised;
            if la && !lb { is_classic_int_window(a) }
            else if lb && !la { is_classic_int_window(b) }
            else { Flag::Lowered }
        }
        _ => Flag::Lowered,
    }
}

pub(super) fn row_preorder_key<N>(row: &FactRow<N>) -> PreorderKey {
    match row.bindings.iter().find(|s| s.slot == Count(0)) {
        Some(slot0) => PreorderKey { start: slot0.start, inv_end: Offset(u32::MAX - slot0.end.0) },
        None => PreorderKey { start: Offset(u32::MAX), inv_end: Offset(u32::MAX) },
    }
}

//! Pure data contracts for budgeted SDK scalar expressions, series, inline predicates, and modifiers.

use super::super::ir_ids::types::{ArenaDepth, StarInt, StarText, TickCount};
use ryo::query::select::{Cond, Expr, Flow, PropRef, Property, WindowSeries};
use std::sync::Arc;

mod conversions;

/// Five closed comparator modifiers exposed in Starlark (`not_`, `gt`, `ge`, `lt`, `le`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ModifierOp {
    /// Negation (`not_`).
    Not,
    /// Strictly greater than (`gt`).
    Gt,
    /// Greater than or equal (`ge`).
    Ge,
    /// Strictly less than (`lt`).
    Lt,
    /// Less than or equal (`le`).
    Le,
}

/// Reference-counted opaque handle to a shared canonical [`Flow`] query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FlowHandle(pub(crate) Arc<Flow>);

/// Canonical [`Flow`] paired with its pre-accounted native byte footprint for `From` conversion into [`ExprVal`].
pub(crate) struct BudgetedFlow {
    /// Canonical SDK control-flow query.
    pub(crate) flow: Flow,
    /// Pre-accounted owned native byte footprint across both `Expr` and `FlowHandle`.
    pub(crate) payload_bytes: TickCount,
}

/// Closed origin tag distinguishing bare property reads and flow queries from compound scalar expressions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ExprOrigin {
    /// Direct `var.<prop>` property read eligible for inline joins and `MatchKeySide::Prop`.
    BareRead(PropRef),
    /// Control-flow reachability query eligible inside `.has(path_before(...))`.
    Flow(FlowHandle),
    /// Literal, transform, or compound scalar expression (`MatchKeySide::Expr`).
    Compound,
}

/// Canonical SDK [`Expr`] paired with origin classification, DAG budget counters, and byte footprint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExprVal {
    /// Canonical SDK scalar expression.
    pub(crate) expr: Expr,
    /// Whether `expr` is a bare `PropRef`, a `Flow` query, or a compound expression.
    pub(crate) origin: ExprOrigin,
    /// Total expression/series nodes counted for DAG-sharing budget checks.
    pub(crate) nodes: TickCount,
    /// Maximum nesting depth counted for DAG-sharing budget checks.
    pub(crate) depth: ArenaDepth,
    /// Proportional native byte footprint of literal text/sets embedded in `expr`.
    pub(crate) payload_bytes: TickCount,
}

/// Canonical SDK [`Cond`] paired with its proportional native byte footprint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CondVal {
    /// Canonical SDK scalar or CFG condition.
    pub(crate) cond: Cond,
    /// Proportional native byte footprint of literals embedded in `cond`.
    pub(crate) payload_bytes: TickCount,
}

/// Canonical SDK [`WindowSeries`] paired with DAG budget counters and byte footprint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SeriesVal {
    /// Canonical SDK window series.
    pub(crate) series: WindowSeries,
    /// Total expression/series nodes counted for DAG-sharing budget checks.
    pub(crate) nodes: TickCount,
    /// Maximum nesting depth counted for DAG-sharing budget checks.
    pub(crate) depth: ArenaDepth,
    /// Proportional native byte footprint of literals embedded in `series`.
    pub(crate) payload_bytes: TickCount,
}

/// Value wrapped inside a modifier (`not_`, `gt`, `ge`, `lt`, `le`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ModifierPayload {
    /// Single UTF-8 string operand.
    Text(StarText),
    /// Non-empty list of UTF-8 strings.
    TextList(Vec<StarText>),
    /// Non-empty table of fixed-arity UTF-8 string tuples.
    TupleSet(Vec<Vec<StarText>>),
    /// Signed 64-bit integer operand.
    Number(StarInt),
    /// Arbitrary scalar expression or property reference.
    Expr(ExprVal),
}

/// Predicate value carried by an inline kwarg on an anchor step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PredValue {
    /// Plain UTF-8 string literal.
    Text(StarText),
    /// List of UTF-8 string literals.
    TextList(Vec<StarText>),
    /// Signed 64-bit integer literal.
    Number(StarInt),
    /// Raised boolean literal (`True`).
    FlagTrue,
    /// Lowered boolean literal (`False`).
    FlagFalse,
    /// Scalar expression or cross-node property reference.
    Expr(ExprVal),
    /// Modified operand (`not_`, `gt`, `ge`, `lt`, `le`).
    Modified {
        /// Comparison modifier.
        op: ModifierOp,
        /// Inner operand.
        payload: ModifierPayload,
    },
}

/// Closed inline predicate target key on a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PredKey {
    /// Exact text equality or set membership (`text`).
    Text,
    /// Prefix check (`starts_with`).
    StartsWith,
    /// Suffix check (`ends_with`).
    EndsWith,
    /// Operator spelling (`op`).
    Op,
    /// Operator/modifier tag (`tag`).
    Tag,
    /// Regex search/exclusion (`matches`).
    Matches,
    /// Regex capture (`capture`).
    Capture,
    /// 1-based line number (`line`).
    Line,
    /// First token on line (`line_head = True`).
    LineHead,
    /// Any built-in or syntax property name.
    Prop(Property),
}

/// One inline keyword predicate unpacked from a Starlark step call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InlinePred {
    /// Target property or lexical predicate.
    pub(crate) key: PredKey,
    /// Unpacked predicate value.
    pub(crate) value: PredValue,
}

//! Operator tags for pure budgeted expression and window series construction.

/// Binary arithmetic or string-concatenation operator for `ExprVal`.
#[derive(Clone, Copy)]
pub(crate) enum BinaryExprOp {
    /// `lhs + rhs`.
    Add,
    /// `lhs - rhs`.
    Subtract,
    /// `concat(lhs, rhs)`.
    Concat,
}

/// Binary series operator (`series_diff` / `series_prior_max`).
#[derive(Clone, Copy)]
pub(crate) enum BinarySeriesOp {
    /// `series_diff(a, b)`.
    Difference,
    /// `series_prior_max(order, values)`.
    PriorMax,
}

/// Closed query-element cap domain checked by [`BudgetView`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LowerLimitKind {
    /// Arena nodes (`MAX_LOWER_NODES`).
    Nodes,
    /// Clause-level conditions (`MAX_LOWER_CONDS`).
    Conds,
    /// Extra payload fields (`MAX_LOWER_FIELDS`).
    Fields,
}

/// Series aggregate function (`maximum` / `distinct_count`).
#[derive(Clone, Copy)]
pub(crate) enum SeriesAggOp {
    /// `maximum(series)`.
    Maximum,
    /// `distinct_count(series)`.
    DistinctCount,
}

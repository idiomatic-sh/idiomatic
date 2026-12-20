//! Nominal gate reader outcome for recursive producer demand.

/// Outcome of opening a gating producer before executing a dependent step.
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
pub(in crate::run_driver) enum GateReader<R> {
    /// Gating producer produced zero rows, so the dependent step short-circuits to empty.
    Empty,
    /// Gating producer has at least one row available through this reader.
    Open(R),
}

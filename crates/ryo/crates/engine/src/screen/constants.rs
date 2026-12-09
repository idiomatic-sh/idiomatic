//! Wire names for screen measuring points, counts, and per-binding outcomes.

use instrumentation::{
    CountName, OutcomeName, PointName, count_literal, outcome_literal, point_literal,
};

/// Measuring point for owner-side screen preparation.
pub(crate) const SCREEN_PREPARE: PointName = point_literal(b"screen.prepare");

/// Measuring point for the per-file contents pass.
pub(crate) const SCREEN_CONTENTS: PointName = point_literal(b"screen.contents");

/// Measuring point for the per-file witness checks pass.
pub(crate) const SCREEN_CHECKS: PointName = point_literal(b"screen.checks");

/// Measuring point for the witness runner strategy.
pub(crate) const SCREEN_WITNESS_RUN: PointName = point_literal(b"screen.witness.run");

/// Measuring point for the content-clauses strategy.
pub(crate) const SCREEN_CLAUSES: PointName = point_literal(b"screen.clauses");

/// Measuring point for the witness test-pricing strategy.
pub(crate) const SCREEN_PRICE: PointName = point_literal(b"screen.price");

/// Sub-phase point for live-root discovery during preparation.
pub(crate) const SCREEN_PREPARE_LIVE: PointName = point_literal(b"screen.prepare.live");

/// Sub-phase point for exact certificate construction during preparation.
pub(crate) const SCREEN_PREPARE_PROOF: PointName = point_literal(b"screen.prepare.proof");

/// Sub-phase point for binding content clauses during preparation.
pub(crate) const SCREEN_PREPARE_BIND_CLAUSES: PointName =
    point_literal(b"screen.prepare.bind_clauses");

/// Sub-phase point for populating file projections during contents screening.
pub(crate) const SCREEN_CONTENTS_POPULATE: PointName = point_literal(b"screen.contents.populate");

/// Sub-phase point for evaluating witness expressions during checks.
pub(crate) const SCREEN_CHECKS_WITNESS: PointName = point_literal(b"screen.checks.witness");

/// Sub-phase point for evaluating exact certificates during checks.
pub(crate) const SCREEN_CHECKS_EXACT: PointName = point_literal(b"screen.checks.exact");

/// Measurement count name for input bindings or rules.
pub(crate) const ROWS_IN: CountName = count_literal(b"rows_in");

/// Measurement count name for surviving bindings or prepared rules.
pub(crate) const ROWS_OUT: CountName = count_literal(b"rows_out");

/// Outcome label for bindings left to run.
pub(crate) const OUTCOME_RUN: OutcomeName = outcome_literal(b"run");

/// Outcome label for cross-file bindings with absent local inputs.
pub(crate) const OUTCOME_ABSENT: OutcomeName = outcome_literal(b"absent");

/// Outcome label for bindings retired early as empty.
pub(crate) const OUTCOME_SKIP: OutcomeName = outcome_literal(b"skip");

/// Outcome label for bindings offering certified exact nodes.
pub(crate) const OUTCOME_EXACT_CANDIDATE: OutcomeName = outcome_literal(b"exact_candidate");

/// Outcome label for bindings proposed empty pending late coverage.
pub(crate) const OUTCOME_DEFERRED_EMPTY: OutcomeName = outcome_literal(b"deferred_empty");

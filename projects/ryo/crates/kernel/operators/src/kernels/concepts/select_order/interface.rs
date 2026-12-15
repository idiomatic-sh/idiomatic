//! Select the first reader for ordered pair workloads.
use crate::kernels::types::BoundCondition;
use crate::operands::types::ProbeMark;
use crate::prepare::types::{BoundNode, PreparedProgram};
use crate::steps::types::RelationInput;
use crate::steps::types::SourceOrdinal;
use rustc_hash::FxHashSet;

/// Choose evaluation order without changing which faults are observable.
pub trait SelectOrderServicePort {
    /// Default probe side, respecting an explicit in-range probe marker.
    fn partner_ordinal(&self, probe: &ProbeMark) -> SourceOrdinal;
    /// The input opposite the probe side.
    fn kept_ordinal(&self, partner: SourceOrdinal) -> SourceOrdinal;
    /// Restore logical input order after driving the more selective side.
    fn order_pair_readers<R>(&self, partner: SourceOrdinal, kept: R, matched: R) -> [R; 2];
    /// Select the second input to evaluate, preserving any possible fault order.
    fn choose_pair_partner(
        &self,
        program: &PreparedProgram,
        node: &BoundNode,
        fills: &FxHashSet<RelationInput>,
        condition: BoundCondition<'_>,
        probe: &ProbeMark,
    ) -> SourceOrdinal;
    /// Return the input to open first for an as-of or ordered match.
    fn choose_paired_first(
        &self,
        program: &PreparedProgram,
        node: &BoundNode,
        fills: &FxHashSet<RelationInput>,
    ) -> SourceOrdinal;
}

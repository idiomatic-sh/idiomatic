//! Operations that combine matching syntax alternatives.
use super::types::{UnionMaterialize, UnionState};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::types::PrefixResolution;
use crate::prepare::concepts::prefix::types::{
    PrefixMatcher, PrefixMatcherId, SyntaxPrefixProgram,
};
use crate::run::concepts::prefix_materialize::types::HitColumns;
use crate::run::concepts::prefix_pattern_eval::types::PatternState;
use crate::run::types::FileBuffers;
use crate::run::types::{NativeExtent, NodeTable, PrefixPassInput};
use crate::steps::types::RelationInput;
use instrumentation::Instruments;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Materialize bound union branches from syntax matches.
pub trait PrefixUnionServicePort {
    /// Recorder chosen at construction.
    type Kit: Instruments;
    /// Use this recorder for every file-scoped writer.
    fn observer(&self) -> &Self::Kit;

    /// Retain the selected extent provider for the complete scan or probe.
    type Extents<F>: PrefixExtentServicePort + From<F>
    where
        F: FnMut(RelationInput) -> NativeExtent;
    /// Propagate settled branch outcomes to their active unions.
    fn prescreen_union_matchers(&self, program: &SyntaxPrefixProgram, outcomes: UnionState<'_>);

    /// Select a writer bound to this file's dictionary and worker frame.
    type Writer<'a, S, R>: PrefixUnionWriterServicePort<S>
        + From<(&'a Self, FrameLoan<&'a mut FileBuffers<S>>, &'a mut R)>
        + 'a
    where
        Self: 'a,
        S: Tables + 'a,
        R: FileResourcesServicePort + 'a;
    /// Lazily resolve `Pending*` branches of a `Union` matcher inside the stop policy,
    /// short-circuiting immediately as soon as any branch proves non-empty or falls back.
    ///
    /// # Errors
    /// Propagates a malformed anchor from a pending branch.
    fn eval_pending_union(
        &self,
        program: &SyntaxPrefixProgram,
        mid: PrefixMatcherId,
        input: &PrefixPassInput<'_>,
        budget: Count,
        outcomes: &mut PatternState<'_>,
    ) -> Result<(), OperatorFault>;
}

/// Materialize all branches against the same store and dictionary.
pub trait PrefixUnionWriterServicePort<S: Tables> {
    /// Resolve and materialize a `MatcherPlan::Union` node across all branches with full fault parity.
    ///
    /// # Errors
    /// Returns any fault raised while projecting or combining the branch rows.
    fn materialize_union(
        &mut self,
        ctx: &UnionMaterialize<'_>,
        inputs: &HitColumns<'_>,
    ) -> Result<PrefixResolution<NodeTable<S::Table>>, OperatorFault>;
}

/// Resolve each matcher over the same set of visible relations.
pub trait PrefixExtentServicePort {
    /// Require a common native extent across every element and edge relation.
    fn resolve_matcher_extent(
        &mut self,
        prefix: &SyntaxPrefixProgram,
        matcher: &PrefixMatcher,
    ) -> PrefixResolution<NativeExtent>;
}

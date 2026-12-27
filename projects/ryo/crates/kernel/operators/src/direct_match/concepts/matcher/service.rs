//! Zero-alloc flat register bytecode matcher session and entrypoints.

use super::constants::UNRESOLVED_FI;
use super::interface::{MatcherServicePort, MatcherSessionServicePort};
use super::types::{
    Cand, MatchTarget, MatcherState, MatcherWorkerScratch, NodeStep, RootNode, RootTokenCache,
    RootTokenState, TimeStamp, TokenRootAnchor, VmRun,
};
use crate::direct_match::schema::{ClauseId, CompiledClause, MatcherTiming, Nanos};
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;

mod axes;
mod axes_ancestors;
mod axes_child;
mod axes_child_through;
mod cache;
mod checks;
mod descendant;
mod descendant_keyed;
mod descendant_keyed_index;
mod dispatch;
mod keyed;
mod keyed_extract;
mod local;
mod local_join;
mod session;
mod session_end_sub;
mod sibling;
mod sibling_items;

/// Concrete `MatcherServicePort` retaining instrumentation and reusable worker-local scratch buffers.
pub(super) struct MatcherService<I> {
    /// Instrumentation kit borrowed into per-file matcher sessions.
    instruments: I,
    /// Lifetime-free reusable scratch buffers persisted across files on this worker.
    scratch: MatcherWorkerScratch,
}

impl<I> MatcherService<I>
where
    I: Instruments,
{
    /// Construct a `MatcherService` retaining `instruments` and empty reusable scratch buffers.
    pub(super) fn new(instruments: I) -> Self {
        Self {
            instruments,
            scratch: MatcherWorkerScratch::new(),
        }
    }
}

impl<I> MatcherServicePort for MatcherService<I>
where
    I: Instruments,
{
    type Kit = I;

    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = MatcherSessionService<'a, Self, T>
    where
        Self: 'a;

    #[inline]
    fn kit(&self) -> &Self::Kit {
        self.instruments
            .measure_leaf(PointName::from(module_path!()), || &self.instruments)
    }
}

/// Per-file bound matcher session borrowing the instrumentation kit, worker scratch home, and one live syntax tree.
pub(super) struct MatcherSessionService<'a, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Instrumentation kit for timing and leaf measurement.
    pub(super) instruments: &'a Owner::Kit,
    /// Worker-local scratch storage reclaimed on drop so lifetime-free buffers persist across files.
    scratch_home: &'a mut MatcherWorkerScratch,
    /// Borrowed syntax tree for structural navigation and fact queries.
    pub(super) tree: &'a T,
    /// Reusable per-file VM scratch buffers and caches.
    pub(super) state: MatcherState<T::Node>,
}

impl<'a, Owner, T> MatcherSessionService<'a, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Construct a per-file matcher session borrowing `instruments`, `scratch_home`, and `tree`.
    pub(super) fn new(
        instruments: &'a Owner::Kit,
        scratch_home: &'a mut MatcherWorkerScratch,
        tree: &'a T,
    ) -> Self {
        let state = cache::take_state(scratch_home);
        Self {
            instruments,
            scratch_home,
            tree,
            state,
        }
    }

    /// Capture a monotonic nanosecond timestamp when granular matcher timing is active.
    #[inline]
    pub(super) fn stamp(&self, step: &NodeStep<'_, T::Node>) -> TimeStamp {
        match step.timing {
            MatcherTiming::Active(_) => TimeStamp::Recorded(Nanos(self.instruments.now_ns())),
            MatcherTiming::Unobserved => TimeStamp::Unobserved,
        }
    }
}

impl<Owner, T> Drop for MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    fn drop(&mut self) {
        self.scratch_home.reclaim_from(&mut self.state);
    }
}

impl<'a, I, T> From<(&'a mut MatcherService<I>, &'a T)>
    for MatcherSessionService<'a, MatcherService<I>, T>
where
    I: Instruments,
    T: SyntaxTreeServicePort,
{
    fn from((owner, tree): (&'a mut MatcherService<I>, &'a T)) -> Self {
        Self::new(&owner.instruments, &mut owner.scratch, tree)
    }
}

impl<Owner, T> MatcherSessionServicePort<T::Node> for MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    #[inline]
    fn reset_for_program(&mut self) {
        self.state.reset_for_program();
    }

    #[inline]
    fn begin_node(&mut self, node: T::Node, cache_root_tokens: RootTokenCache) {
        self.state.root_node = RootNode::Bound(node);
        self.state.root_tokens_state = RootTokenState::Empty;
        self.state.cache_root_tokens = cache_root_tokens;
    }

    #[inline]
    fn match_root(
        &mut self,
        target: &mut MatchTarget<'_, '_, T::Node>,
        cid: ClauseId,
        node: T::Node,
        facts: NodeFacts,
        clause: &CompiledClause,
    ) -> Result<(), WalkError> {
        let instruments = self.instruments;
        instruments.measure_leaf(PointName::from(module_path!()), || {
            let root_cand = Cand::Node {
                node,
                facts,
                fi: UNRESOLVED_FI,
            };
            let orig_base = target.step.base_ancestors;
            let mut run = VmRun {
                step: target.step,
                orig_base,
                prog: &clause.vm,
                cid,
                uses_index: clause.uses_index,
                anc_count_queries: &clause.anc_count_queries,
                hits: target.hits,
            };
            dispatch::DispatchStage { svc: self }.run_vm(&mut run, root_cand)
        })
    }

    #[inline]
    fn match_token_root(
        &mut self,
        target: &mut MatchTarget<'_, '_, T::Node>,
        cid: ClauseId,
        anchor: TokenRootAnchor<T::Node>,
        clause: &CompiledClause,
    ) -> Result<(), WalkError> {
        let instruments = self.instruments;
        instruments.measure_leaf(PointName::from(module_path!()), || {
            let root_cand = Cand::Token {
                owner: anchor.owner,
                token: anchor.token,
                fi: anchor.field_index,
                pos: anchor.field_index,
            };
            let orig_base = target.step.base_ancestors;
            let mut run = VmRun {
                step: target.step,
                orig_base,
                prog: &clause.vm,
                cid,
                uses_index: clause.uses_index,
                anc_count_queries: &clause.anc_count_queries,
                hits: target.hits,
            };
            dispatch::DispatchStage { svc: self }.run_vm(&mut run, root_cand)
        })
    }
}

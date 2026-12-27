//! Zero-alloc flat register bytecode matcher session and entrypoints.

use super::constants::UNRESOLVED_FI;
use super::interface::{MatcherServicePort, MatcherSessionServicePort};
use super::types::{
    Cand, MatchTarget, MatcherScratch, MatcherState, MatcherWorkerScratch, RootNode,
    RootTokenCache, RootTokenState, TokenRootAnchor, VmRun,
};
use crate::direct_match::schema::{ClauseId, CompiledClause, MatcherObserver};
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use std::mem;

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
pub(crate) mod local;
mod local_join;
mod session;
mod session_end_sub;
mod sibling;
mod sibling_items;

/// Stateless concrete `MatcherServicePort` retaining only the instrumentation kit.
pub(super) struct MatcherService<I> {
    /// Instrumentation kit borrowed into per-file matcher sessions.
    instruments: I,
}

impl<I> MatcherService<I>
where
    I: Instruments,
{
    /// Construct a stateless `MatcherService` retaining `instruments`.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> MatcherServicePort for MatcherService<I>
where
    I: Instruments,
{
    type Kit = I;

    type Session<'a, T: SyntaxTreeServicePort + 'a, O: MatcherObserver>
        = MatcherSessionService<'a, Self, T, O>
    where
        Self: 'a;

    fn new_scratch(&self) -> MatcherScratch {
        MatcherScratch::empty()
    }

    #[inline]
    fn kit(&self) -> &Self::Kit {
        self.instruments
            .measure_leaf(PointName::from(module_path!()), || &self.instruments)
    }
}

/// Per-file bound matcher session borrowing the instrumentation kit, worker scratch home, and one live syntax tree.
pub(super) struct MatcherSessionService<'a, Owner, T, O>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    /// Instrumentation kit for timing and leaf measurement.
    pub(super) instruments: &'a Owner::Kit,
    /// Worker-local scratch storage reclaimed on drop so lifetime-free buffers persist across files.
    scratch_home: &'a mut MatcherWorkerScratch,
    /// Borrowed syntax tree for structural navigation and fact queries.
    pub(super) tree: &'a T,
    /// Reusable per-file VM scratch buffers and caches.
    pub(super) state: MatcherState<T::Node>,
    /// Monomorphized zero-cost per-session timing observer (`QuietMatcherObserver` ZST on hot path).
    pub(super) observer: O,
}

impl<'a, Owner, T, O> MatcherSessionService<'a, Owner, T, O>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    /// Construct a per-file matcher session borrowing `instruments`, `scratch_home`, and `tree`.
    pub(super) fn new(
        instruments: &'a Owner::Kit,
        scratch_home: &'a mut MatcherWorkerScratch,
        tree: &'a T,
        observer: O,
    ) -> Self {
        let state = cache::take_state(scratch_home);
        Self {
            instruments,
            scratch_home,
            tree,
            state,
            observer,
        }
    }

    /// Capture a monotonic nanosecond timestamp via the monomorphized observer.
    #[inline]
    pub(super) fn stamp(&self) -> O::Stamp {
        self.observer.stamp(|| self.instruments.now_ns())
    }
}

impl<Owner, T, O> Drop for MatcherSessionService<'_, Owner, T, O>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    fn drop(&mut self) {
        self.scratch_home.reclaim_from(&mut self.state);
    }
}

impl<'a, I, T, O> From<(&'a MatcherService<I>, &'a mut MatcherScratch, &'a T, O)>
    for MatcherSessionService<'a, MatcherService<I>, T, O>
where
    I: Instruments,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    fn from(
        (owner, scratch, tree, observer): (&'a MatcherService<I>, &'a mut MatcherScratch, &'a T, O),
    ) -> Self {
        Self::new(&owner.instruments, &mut scratch.0, tree, observer)
    }
}

impl<Owner, T, O> MatcherSessionServicePort<T::Node, O> for MatcherSessionService<'_, Owner, T, O>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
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

    #[inline]
    fn take_observer(&mut self) -> O {
        mem::replace(&mut self.observer, O::empty())
    }
}

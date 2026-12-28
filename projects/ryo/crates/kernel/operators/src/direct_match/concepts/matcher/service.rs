//! Zero-alloc flat register bytecode matcher session and entrypoints.

use super::constants::UNRESOLVED_FI;
use super::interface::{MatcherServicePort, MatcherSessionServicePort};
use super::types::{
    Cand, MatchTarget, MatcherScratch, MatcherState, MatcherWorkerScratch, RootNode,
    RootTokenCache, RootTokenState, TokenRootAnchor, VmRun,
};
use crate::direct_match::concepts::trie_dispatch::interface::DagResumeHit;
use crate::direct_match::concepts::vm_ir::trie::MAX_DAG_RESUME_NODES;
use crate::direct_match::schema::internal::{AncKindsRef, DirectBoundNode};
use crate::direct_match::schema::{
    BoundSlot, ClauseId, CompiledClause, DirectProgram, MatcherObserver, NodeIdentity,
};
use crate::direct_walk::schema::AncestorFrame;
use instrumentation::{Instruments, PointName};
use ryo_language::Count;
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
    fn match_root_resume(
        &mut self,
        target: &mut MatchTarget<'_, '_, T::Node>,
        program: &DirectProgram,
        resume: &DagResumeHit<T::Node>,
        root: T::Node,
        root_facts: NodeFacts,
        clause: &CompiledClause,
    ) -> Result<(), WalkError> {
        let instruments = self.instruments;
        instruments.measure_leaf(PointName::from(module_path!()), || {
            let Some(spec) = program.body.resume_specs.get(usize::from(resume.spec_id)) else {
                return Err(WalkError::Library);
            };
            let count = usize::from(resume.node_len);
            if count > MAX_DAG_RESUME_NODES {
                return Err(WalkError::Library);
            }
            let mut facts_buf = [root_facts; MAX_DAG_RESUME_NODES];
            for idx in 0..count {
                if let (Some(&node), Some(dst)) = (resume.nodes.get(idx), facts_buf.get_mut(idx)) {
                    *dst = if node == root {
                        root_facts
                    } else {
                        self.tree.node(node)
                    };
                }
            }
            self.state.truncate_slots(0);
            for bind in &spec.regs {
                let nidx = usize::from(bind.node_idx);
                let (Some(&node), Some(&facts)) = (resume.nodes.get(nidx), facts_buf.get(nidx))
                else {
                    return Err(WalkError::Library);
                };
                self.state.set_reg(
                    Count(usize::from(bind.reg)),
                    Cand::Node {
                        node,
                        facts,
                        fi: UNRESOLVED_FI,
                    },
                );
            }
            for bind in &spec.slots {
                let nidx = usize::from(bind.node_idx);
                let (Some(&node), Some(&facts)) = (resume.nodes.get(nidx), facts_buf.get(nidx))
                else {
                    return Err(WalkError::Library);
                };
                self.state.slots.push(BoundSlot {
                    slot: Count(usize::from(bind.slot)),
                    id: NodeIdentity {
                        start: facts.span.start,
                        end: facts.span.end,
                        kind: facts.kind,
                    },
                    start: facts.span.start,
                    end: facts.span.end,
                    field_index: UNRESOLVED_FI,
                    node: DirectBoundNode::Node(node),
                    anc_ref: AncKindsRef::None,
                });
            }
            let saved_extra = target.step.extra_ancestors.len();
            for &anc_idx in &spec.extra_anc_nodes {
                let nidx = usize::from(anc_idx);
                let (Some(&node), Some(&facts)) = (resume.nodes.get(nidx), facts_buf.get(nidx))
                else {
                    target.step.extra_ancestors.truncate(saved_extra);
                    return Err(WalkError::Library);
                };
                target.step.extra_ancestors.push(AncestorFrame {
                    node,
                    kind: facts.kind,
                });
            }
            let orig_base = target.step.base_ancestors;
            let mut run = VmRun {
                step: target.step,
                orig_base,
                prog: &clause.vm,
                cid: resume.cid,
                uses_index: clause.uses_index,
                anc_count_queries: &clause.anc_count_queries,
                hits: target.hits,
            };
            let res = dispatch::DispatchStage { svc: self }
                .run_vm_at(&mut run, Count(usize::from(spec.resume_pc)));
            run.step.extra_ancestors.truncate(saved_extra);
            res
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

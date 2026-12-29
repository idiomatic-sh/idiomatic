//! Zero-alloc flat register bytecode matcher session and entrypoints.

use self::checks::ChecksStage;
use super::constants::UNRESOLVED_FI;
use super::interface::{MatcherServicePort, MatcherSessionServicePort};
use super::types::{
    Cand, MatchTarget, MatcherScratch, MatcherState, MatcherWorkerScratch, RootNode,
    RootTokenCache, RootTokenState, TokenRootAnchor, VmRun,
};
use crate::direct_match::concepts::decision_dag::interface::DagResumeHit;
use crate::direct_match::concepts::vm_ir::ops::VmOp;
use crate::direct_match::concepts::vm_ir::trie::MAX_DAG_RESUME_NODES;
use crate::direct_match::schema::{ClauseId, CompiledClause, DirectProgram};
use crate::direct_walk::schema::AncestorFrame;
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Count, Flag};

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

    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = MatcherSessionService<'a, Self, T>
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

/// Non-instrumented, observer-free core matcher state parameterized ONLY by `T`.
///
/// All VM opcode dispatch, axis traversal, keyed sibling/descendant indices, and local checks
/// operate on `MatcherCore<'_, T>` so the matcher body is monomorphized once per syntax tree `T`
/// rather than multiplied across `Instruments` kits or execution observers.
pub(super) struct MatcherCore<'a, T>
where
    T: SyntaxTreeServicePort,
{
    /// Borrowed syntax tree for structural navigation and fact queries.
    pub(super) tree: &'a T,
    /// Reusable per-file VM scratch buffers and caches.
    pub(super) state: MatcherState<T::Node>,
}

/// Per-file bound matcher session borrowing the instrumentation kit, worker scratch home, and one live syntax tree.
pub(super) struct MatcherSessionService<'a, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Instrumentation kit for coarse leaf measurement at the session boundary.
    instruments: &'a Owner::Kit,
    /// Worker-local scratch storage reclaimed on drop so lifetime-free buffers persist across files.
    scratch_home: &'a mut MatcherWorkerScratch,
    /// Non-instrumented core matcher state parameterized ONLY by `T`.
    pub(super) core: MatcherCore<'a, T>,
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
            core: MatcherCore { tree, state },
        }
    }
}

impl<Owner, T> Drop for MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    fn drop(&mut self) {
        self.scratch_home.reclaim_from(&mut self.core.state);
    }
}

impl<'a, I, T> From<(&'a MatcherService<I>, &'a mut MatcherScratch, &'a T)>
    for MatcherSessionService<'a, MatcherService<I>, T>
where
    I: Instruments,
    T: SyntaxTreeServicePort,
{
    fn from(
        (owner, scratch, tree): (&'a MatcherService<I>, &'a mut MatcherScratch, &'a T),
    ) -> Self {
        Self::new(&owner.instruments, &mut scratch.0, tree)
    }
}

impl<Owner, T> MatcherSessionServicePort<T::Node> for MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    #[inline]
    fn reset_for_program(&mut self) {
        self.core.state.reset_for_program();
    }

    #[inline]
    fn begin_node(&mut self, node: T::Node, cache_root_tokens: RootTokenCache) {
        self.core.state.root_node = RootNode::Bound(node);
        self.core.state.root_tokens_state = RootTokenState::Empty;
        self.core.state.cache_root_tokens = cache_root_tokens;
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
                indexed_slots: &clause.indexed_slots,
                anc_count_queries: &clause.anc_count_queries,
                hits: target.hits,
            };
            dispatch::DispatchStage {
                svc: &mut self.core,
            }
            .run_vm(&mut run, root_cand)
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
            let nodes = resume.nodes.get(..count).ok_or(WalkError::Library)?;
            // Consume the leading borrowed instructions in program order. Registers,
            // captures, and ancestors are only needed by the remaining instructions.
            let mut pc = usize::from(spec.resume_pc);
            let checks = ChecksStage {
                svc: &mut self.core,
            };
            while let Some(VmOp::CheckFact { reg, test }) = clause.vm.ops.get(pc)
                && local::borrows_fact(test) == Flag::Raised
            {
                let Ok(idx) = spec.regs.binary_search_by_key(reg, |bind| bind.reg) else {
                    return Err(WalkError::Library);
                };
                let node = spec
                    .regs
                    .get(idx)
                    .and_then(|bind| nodes.get(usize::from(bind.node_idx)))
                    .ok_or(WalkError::Library)?;
                if checks.test_borrowed(*node, test)? == Flag::Lowered {
                    return Ok(());
                }
                pc += 1;
            }
            let mut facts_buf = [root_facts; MAX_DAG_RESUME_NODES];
            for (&node, dst) in nodes.iter().zip(&mut facts_buf) {
                if node != root {
                    *dst = self.core.tree.node(node);
                }
            }
            self.core.state.truncate_slots(0);
            for bind in &spec.regs {
                let nidx = usize::from(bind.node_idx);
                let (Some(&node), Some(&facts)) = (nodes.get(nidx), facts_buf.get(nidx)) else {
                    return Err(WalkError::Library);
                };
                self.core.state.set_reg(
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
                let (Some(&node), Some(&facts)) = (nodes.get(nidx), facts_buf.get(nidx)) else {
                    return Err(WalkError::Library);
                };
                self.core.state.slots.push(local::make_bound_slot(
                    Count(usize::from(bind.slot)),
                    Cand::Node {
                        node,
                        facts,
                        fi: UNRESOLVED_FI,
                    },
                ));
            }
            let saved_extra = target.step.extra_ancestors.len();
            for &anc_idx in &spec.extra_anc_nodes {
                let nidx = usize::from(anc_idx);
                let (Some(&node), Some(&facts)) = (nodes.get(nidx), facts_buf.get(nidx)) else {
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
                indexed_slots: &clause.indexed_slots,
                anc_count_queries: &clause.anc_count_queries,
                hits: target.hits,
            };
            let res = dispatch::DispatchStage {
                svc: &mut self.core,
            }
            .run_vm_at(&mut run, Count(pc));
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
                indexed_slots: &clause.indexed_slots,
                anc_count_queries: &clause.anc_count_queries,
                hits: target.hits,
            };
            dispatch::DispatchStage {
                svc: &mut self.core,
            }
            .run_vm(&mut run, root_cand)
        })
    }
}

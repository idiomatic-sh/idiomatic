//! Zero-alloc flat register bytecode matcher session and entrypoints.

use super::constants::UNRESOLVED_FI;
use super::interface::{MatcherServicePort, MatcherSessionServicePort};
use super::types::{Cand, MatcherState, NodeStep, RootNode, RootTokenCache, TimeStamp};
use crate::direct_match::schema::{ClauseId, CompiledClause, MatcherTiming, Nanos, StructuralHit};
use crate::direct_walk::schema::AncestorFrame;
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, SyntaxToken};
use ryo_language::{Count, Flag};

mod axes;
mod axes_ancestors;
mod axes_child;
mod cache;
mod checks;
mod descendant;
mod dispatch;
mod dispatch_slow;
mod keyed;
mod keyed_extract;
mod keyed_small;
mod local;
mod local_join;
mod session;
mod session_end_sub;
mod sibling;

pub(super) struct MatcherService<I> {
    instruments: I,
}

impl<I: Instruments> MatcherService<I> {
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> MatcherServicePort for MatcherService<I> {
    type Kit = I;

    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = MatcherSessionService<'a, Self, T>
    where
        Self: 'a;

    #[inline]
    fn kit(&self) -> &Self::Kit {
        &self.instruments
    }
}

/// Per-file bound matcher session borrowing the instrumentation kit, one live syntax tree, and reusable VM state.
pub(super) struct MatcherSessionService<'a, Owner: MatcherServicePort, T: SyntaxTreeServicePort> {
    instruments: &'a Owner::Kit,
    tree: &'a T,
    state: MatcherState<T::Node>,
}

impl<'a, K: Instruments, Owner: MatcherServicePort<Kit = K>, T: SyntaxTreeServicePort>
    MatcherSessionService<'a, Owner, T>
{
    pub(super) fn new(instruments: &'a K, tree: &'a T) -> Self {
        Self {
            instruments,
            tree,
            state: cache::new_state(),
        }
    }
}

impl<Owner: MatcherServicePort, T: SyntaxTreeServicePort> MatcherSessionService<'_, Owner, T> {
    #[inline]
    fn stamp(&self, step: &NodeStep<'_, T::Node>) -> TimeStamp {
        match step.timing {
            MatcherTiming::Active(_) => TimeStamp::Recorded(Nanos(self.instruments.now_ns())),
            MatcherTiming::Unobserved => TimeStamp::Unobserved,
        }
    }
}

impl<'a, Owner: MatcherServicePort, T: SyntaxTreeServicePort> From<(&'a Owner, &'a T)>
    for MatcherSessionService<'a, Owner, T>
{
    fn from((owner, tree): (&'a Owner, &'a T)) -> Self {
        Self::new(owner.kit(), tree)
    }
}

impl<Owner: MatcherServicePort, T: SyntaxTreeServicePort> MatcherSessionServicePort<T::Node>
    for MatcherSessionService<'_, Owner, T>
{
    #[inline]
    fn begin_node(&mut self, node: T::Node, cache_mode: RootTokenCache) {
        self.state.root_node = RootNode::Bound(node);
        self.state.root_tokens_valid = Flag::Lowered;
        self.state.cache_root_tokens = cache_mode;
    }

    #[inline]
    fn match_root(
        &mut self,
        step: &mut NodeStep<'_, T::Node>,
        cid: ClauseId,
        node: T::Node,
        facts: NodeFacts,
        clause: &CompiledClause,
        hits: &mut Vec<StructuralHit<T::Node>>,
    ) -> Result<(), WalkError> {
        let instruments = self.instruments;
        instruments.measure_leaf(PointName::from(module_path!()), || {
            let root_cand = Cand::Node {
                node,
                facts,
                fi: UNRESOLVED_FI,
            };
            self.run_vm(step, cid, root_cand, clause, hits)
        })
    }

    #[inline]
    fn match_token_root(
        &mut self,
        step: &mut NodeStep<'_, T::Node>,
        cid: ClauseId,
        owner: AncestorFrame<T::Node>,
        token: SyntaxToken,
        fi: Count,
        clause: &CompiledClause,
        hits: &mut Vec<StructuralHit<T::Node>>,
    ) -> Result<(), WalkError> {
        let instruments = self.instruments;
        instruments.measure_leaf(PointName::from(module_path!()), || {
            let root_cand = Cand::Token {
                owner,
                token,
                fi,
                pos: fi,
            };
            self.run_vm(step, cid, root_cand, clause, hits)
        })
    }
}

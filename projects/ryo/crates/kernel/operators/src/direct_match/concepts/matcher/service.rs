//! Zero-alloc flat register bytecode matcher session and entrypoints.

use super::constants::UNRESOLVED_FI;
use super::interface::{MatcherServicePort, MatcherSessionServicePort};
use super::types::{
    Cand, MatcherState, NodeStep, RootNode, RootTokenCache, RootTokenState, TimeStamp,
    TokenRootAnchor,
};
use crate::direct_match::schema::{ClauseId, CompiledClause, MatcherTiming, Nanos, StructuralHit};
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;

mod axes;
mod axes_ancestors;
mod axes_child;
mod cache;
mod checks;
mod descendant;
mod descendant_keyed;
mod dispatch;
mod keyed;
mod keyed_extract;
mod local;
mod local_join;
mod session;
mod session_end_sub;
mod sibling;
mod sibling_items;

/// Concrete `MatcherServicePort` retaining the instrumentation kit for per-file sessions.
pub(super) struct MatcherService<I> {
    /// Instrumentation kit cloned or borrowed into per-file matcher sessions.
    instruments: I,
}

impl<I> MatcherService<I>
where
    I: Instruments,
{
    /// Construct a `MatcherService` retaining `instruments`.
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

    #[inline]
    fn kit(&self) -> &Self::Kit {
        self.instruments
            .measure_leaf(PointName::from(module_path!()), || &self.instruments)
    }
}

/// Per-file bound matcher session borrowing the instrumentation kit, one live syntax tree, and reusable VM state.
pub(super) struct MatcherSessionService<'a, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Instrumentation kit for timing and leaf measurement.
    pub(super) instruments: &'a Owner::Kit,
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
    /// Construct a per-file matcher session borrowing `instruments` and `tree`.
    pub(super) fn new(instruments: &'a Owner::Kit, tree: &'a T) -> Self {
        Self {
            instruments,
            tree,
            state: cache::new_state(),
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

impl<'a, Owner, T> From<(&'a Owner, &'a T)> for MatcherSessionService<'a, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    fn from((owner, tree): (&'a Owner, &'a T)) -> Self {
        Self::new(owner.kit(), tree)
    }
}

impl<Owner, T> MatcherSessionServicePort<T::Node> for MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    #[inline]
    fn begin_node(&mut self, node: T::Node, cache_root_tokens: RootTokenCache) {
        self.state.root_node = RootNode::Bound(node);
        self.state.root_tokens_state = RootTokenState::Empty;
        self.state.cache_root_tokens = cache_root_tokens;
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
            dispatch::run_vm(self, step, cid, root_cand, clause, hits)
        })
    }

    #[inline]
    fn match_token_root(
        &mut self,
        step: &mut NodeStep<'_, T::Node>,
        cid: ClauseId,
        anchor: TokenRootAnchor<T::Node>,
        clause: &CompiledClause,
        hits: &mut Vec<StructuralHit<T::Node>>,
    ) -> Result<(), WalkError> {
        let instruments = self.instruments;
        instruments.measure_leaf(PointName::from(module_path!()), || {
            let root_cand = Cand::Token {
                owner: anchor.owner,
                token: anchor.token,
                fi: anchor.field_index,
                pos: anchor.field_index,
            };
            dispatch::run_vm(self, step, cid, root_cand, clause, hits)
        })
    }
}

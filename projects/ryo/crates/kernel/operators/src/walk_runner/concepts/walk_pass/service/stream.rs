//! Bounded streaming `HitSlab` flush helpers and preorder visitor wrapper for `walk_pass`.

use super::{WalkPassReader, WalkPassService};
use crate::direct_match::concepts::matcher::interface::MatcherSessionServicePort;
use crate::direct_match::concepts::screener::interface::ScreenerServicePort;
use crate::direct_match::concepts::token_roots::interface::TokenRootsServicePort;
use crate::direct_match::concepts::trie_dispatch::interface::TrieDispatchSessionServicePort;
use crate::direct_match::schema::ExecutionObserver;
use crate::direct_match::schema::hit_slab::HitSlab;
use instrumentation::Instruments;
use ryo_language::KindBits;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, NodeInterest, WalkDecision};

/// Bounded `HitSlab` hit count threshold triggering an immediate streaming flush to `Evaluator`.
pub(crate) const HIT_SLAB_FLUSH_THRESHOLD: usize = 16_384;
/// Retained `HitSlab::headers` capacity between streaming chunks on a mega-hit file.
const HIT_SLAB_FLUSH_HEADERS_CAP: usize = 16_384;
/// Retained `HitSlab::bindings` capacity between streaming chunks on a mega-hit file.
const HIT_SLAB_FLUSH_BINDINGS_CAP: usize = 32_768;
/// Retained `HitSlab::anc_counts` capacity between streaming chunks on a mega-hit file.
const HIT_SLAB_FLUSH_ANC_CAP: usize = 16_384;

/// Flush `hits` through `on_chunk` and reset it to bounded warm capacity (cold path on mega-hit files).
#[cold]
#[inline(never)]
fn flush_slab<Node, F>(hits: &mut HitSlab<Node>, on_chunk: &mut F) -> Result<(), WalkError>
where
    F: FnMut(&mut HitSlab<Node>) -> Result<(), WalkError>,
{
    on_chunk(hits)?;
    hits.clear_bounded(
        HIT_SLAB_FLUSH_HEADERS_CAP,
        HIT_SLAB_FLUSH_BINDINGS_CAP,
        HIT_SLAB_FLUSH_ANC_CAP,
    );
    Ok(())
}

/// Flush `hits` immediately if it has reached `HIT_SLAB_FLUSH_THRESHOLD` (single predicted-not-taken branch).
#[inline]
pub(super) fn maybe_flush_slab<Node, F>(
    hits: &mut HitSlab<Node>,
    on_chunk: &mut F,
) -> Result<(), WalkError>
where
    F: FnMut(&mut HitSlab<Node>) -> Result<(), WalkError>,
{
    if hits.len() >= HIT_SLAB_FLUSH_THRESHOLD {
        return flush_slab(hits, on_chunk);
    }
    Ok(())
}

/// Zero-cost preorder visitor wrapper forwarding traversal to `reader` while streaming bounded `HitSlab` chunks.
pub(super) struct StreamingWalkVisitor<'r, 'f, R, F> {
    /// Active walk-pass reader executing structural matching.
    pub(super) reader: &'r mut R,
    /// Streaming chunk callback invoked whenever `reader.hits` reaches `HIT_SLAB_FLUSH_THRESHOLD`.
    pub(super) on_chunk: &'f mut F,
}

impl<Sc, Tr, I, T, O, MS, TDS, F> PreorderVisitorServicePort<T::Node>
    for StreamingWalkVisitor<
        '_,
        '_,
        WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, O, MS, TDS>,
        F,
    >
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    O: ExecutionObserver,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
    F: FnMut(&mut HitSlab<T::Node>) -> Result<(), WalkError>,
{
    #[inline]
    fn interest(&self, kind: KindBits) -> NodeInterest {
        self.reader.interest(kind)
    }

    #[inline]
    fn structural_interest(&self, kind: KindBits) -> NodeInterest {
        self.reader.structural_interest(kind)
    }

    #[inline]
    fn enter(&mut self, node: T::Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        let decision = self.reader.enter(node, facts)?;
        maybe_flush_slab(&mut self.reader.hits, self.on_chunk)?;
        Ok(decision)
    }

    #[inline]
    fn enter_ancestor(&mut self, node: T::Node, kind: KindBits) -> Result<WalkDecision, WalkError> {
        self.reader.enter_ancestor(node, kind)
    }

    #[inline]
    fn leave(&mut self, node: T::Node) {
        self.reader.leave(node);
    }

    #[inline]
    fn visit_leaf(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        self.reader.visit_leaf(node, facts)?;
        maybe_flush_slab(&mut self.reader.hits, self.on_chunk)
    }
}

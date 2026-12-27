//! Indexed binding-root clause dispatch bypassing full preorder AST traversal.

use super::super::types::PassNodeSession;
use super::stream::maybe_flush_slab;
use super::{WalkPassReader, WalkPassService, ascii_mask_contains, slice_span};
use crate::direct_match::concepts::matcher::interface::MatcherSessionServicePort;
use crate::direct_match::concepts::matcher::types::{MatchTarget, NodeStep, RootTokenCache};
use crate::direct_match::concepts::screener::interface::ScreenerServicePort;
use crate::direct_match::concepts::token_roots::interface::TokenRootsServicePort;
use crate::direct_match::concepts::trie_dispatch::interface::TrieDispatchSessionServicePort;
use crate::direct_match::schema::ExecutionObserver;
use crate::direct_match::schema::binding_root::filter_summary_bit;
use crate::direct_match::schema::hit_slab::HitSlab;
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FileSemanticSummary, NodeFacts, SemanticSummaryMask,
};
use ryo_language::{Count, Flag};

/// Lazily loaded facts and leading byte for one candidate binding node.
enum LazyNodeFacts {
    /// Node facts have not been queried yet (no clause matched this node's kind).
    Unloaded,
    /// Loaded node facts and optional first ASCII byte of the node slice.
    Loaded {
        /// Cached facts from `tree.node(node)`.
        facts: NodeFacts,
        /// First source byte (`0xFF` sentinel when empty or non-ASCII).
        first_byte: u8,
    },
}

/// Evaluate all admitted clauses in `group` against one indexed binding `node`.
fn dispatch_binding_node<Sc, Tr, I, T, O, MS, TDS, F>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, O, MS, TDS>,
    group: &[crate::direct_match::schema::binding_root::BindingRootClause],
    node: T::Node,
    on_chunk: &mut F,
) -> Result<(), WalkError>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    O: ExecutionObserver,
    MS: MatcherSessionServicePort<T::Node, O::MatcherObs>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
    F: FnMut(&mut HitSlab<T::Node>) -> Result<(), WalkError>,
{
    let program = reader.input.program;
    let source = reader.input.source;
    let kind = reader.tree.node_kind(node);
    let kidx = Count(usize::from(u16::from(kind)));
    let mut lazy = LazyNodeFacts::Unloaded;
    let mut session_state = PassNodeSession::Idle;

    for br in group {
        if reader.owner.clause_bit_set(reader.scratch, br.cid) == Flag::Lowered
            || br.root_kind.matches(kind) == Flag::Lowered
        {
            continue;
        }
        let Some(clause) = program.body.clauses.get(br.cid.0) else {
            continue;
        };
        let (facts, first_byte) = match lazy {
            LazyNodeFacts::Loaded { facts, first_byte } => (facts, first_byte),
            LazyNodeFacts::Unloaded => {
                let loaded_facts = reader.tree.node(node);
                let nbytes = slice_span(source, loaded_facts.span)?;
                let lead = match nbytes.0.first().copied() {
                    Some(byte) if byte < 128 => byte,
                    _ => 0xFF_u8,
                };
                lazy = LazyNodeFacts::Loaded {
                    facts: loaded_facts,
                    first_byte: lead,
                };
                (loaded_facts, lead)
            }
        };
        if br.check_first_byte == Flag::Raised
            && first_byte < 128
            && ascii_mask_contains(&clause.first_byte, first_byte) == Flag::Lowered
        {
            continue;
        }
        if session_state == PassNodeSession::Idle {
            reader.extra_anc.clear();
            reader.matcher.begin_node(node, RootTokenCache::Direct);
            session_state = PassNodeSession::Begun;
        }
        let before_hits = reader.hits.len();
        let started = reader
            .input
            .observer
            .on_token_hit_start(kidx, clause.rule, br.cid, || {
                reader.owner.instruments.now_ns()
            });
        let mut step = NodeStep {
            source,
            line_starts: &mut reader.scratch.line_starts,
            base_ancestors: &[],
            base_anc_counts: &[],
            extra_ancestors: &mut reader.extra_anc,
            line_tokens: &[],
        };
        let mut target = MatchTarget {
            step: &mut step,
            hits: &mut reader.hits,
        };
        reader
            .matcher
            .match_root(&mut target, br.cid, node, facts, clause)?;
        let added = Count(reader.hits.len().saturating_sub(before_hits));
        reader
            .input
            .observer
            .on_token_hit_end(started, kidx, clause.rule, br.cid, added, || {
                reader.owner.instruments.now_ns()
            });
        maybe_flush_slab(&mut reader.hits, on_chunk)?;
    }
    Ok(())
}

/// Dispatch all active `binding_root_clauses`, grouped by `BindingNodeFilter`, calling
/// `SyntaxTreeServicePort::binding_nodes` at most once per active filter.
pub(super) fn run_binding_root_clauses<Sc, Tr, I, T, O, MS, TDS, F>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, O, MS, TDS>,
    on_chunk: &mut F,
) -> Result<(), WalkError>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    O: ExecutionObserver,
    MS: MatcherSessionServicePort<T::Node, O::MatcherObs>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
    F: FnMut(&mut HitSlab<T::Node>) -> Result<(), WalkError>,
{
    let binding_clauses = &reader.input.program.body.binding_root_clauses;
    let mut group_start = 0_usize;
    while group_start < binding_clauses.len() {
        let Some(first_br) = binding_clauses.get(group_start) else {
            break;
        };
        let filter = first_br.filter;
        let mut group_end = group_start + 1;
        while let Some(next_br) = binding_clauses.get(group_end) {
            if next_br.filter != filter {
                break;
            }
            group_end += 1;
        }
        let group = binding_clauses.get(group_start..group_end).unwrap_or(&[]);
        group_start = group_end;

        let summary_bit = filter_summary_bit(filter);
        let summary_skips = {
            let active = reader.owner.screener.active_view(&reader.scratch.screener);
            summary_bit != SemanticSummaryMask::EMPTY
                && matches!(
                    active.last_semantic_summary,
                    FileSemanticSummary::Supported(summary)
                        if summary.contains(summary_bit) == Flag::Lowered
                )
        };
        if summary_skips {
            continue;
        }
        let any_admitted = group
            .iter()
            .any(|br| reader.owner.clause_bit_set(reader.scratch, br.cid) == Flag::Raised);
        if !any_admitted {
            continue;
        }
        reader.binding_nodes.clear();
        reader.tree.binding_nodes(filter, &mut reader.binding_nodes);
        let node_count = reader.binding_nodes.len();
        for node_idx in 0..node_count {
            let Some(&node) = reader.binding_nodes.get(node_idx) else {
                continue;
            };
            dispatch_binding_node(reader, group, node, on_chunk)?;
        }
    }
    Ok(())
}

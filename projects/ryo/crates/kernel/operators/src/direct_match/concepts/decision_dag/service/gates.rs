//! Leaf fast-gate and sibling-edge checks for `DecisionDagService`.

use super::DecisionDagState;
use super::lookup::ascii_mask_contains;
use crate::direct_match::concepts::decision_dag::interface::DecisionDagInput;
use crate::direct_match::concepts::vm_ir::schema::{
    ClauseFastGate, CompiledNeedle, RequiredNeedle,
};
pub(super) use crate::direct_match::concepts::vm_ir::trie::eval::gate_is_trivial;
use crate::direct_match::schema::internal::{
    FG_HAS_FIRST_BYTE, FG_HAS_MAX_END, FG_HAS_NEEDLES, FG_NEEDLE_TWICE, FG_NEEDS_NEXT,
    FG_NEEDS_PREV,
};
use crate::direct_match::schema::{
    ClauseId, DedupGen, FG_HAS_SCOPED_GUARDS, GateFlags, SourceBytes,
};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;

/// Maximum span length scanned inline for leaf needle gates.
const MAX_INLINE_NEEDLE_SPAN: usize = 2048;

/// Lazily queried sibling-edge availability for the current root node.
pub(super) enum SiblingEdgesCache {
    /// Sibling edges have not yet been queried for this root node.
    Unchecked,
    /// Sibling edges were queried and cached.
    Known(SiblingEdges),
}

/// Fields unpacked from `TrieNode::SingleLeaf`.
pub(super) struct SingleLeafSpec {
    /// Target clause index.
    pub(super) cid: u16,
    /// Admitted-bitset word index.
    pub(super) word: u16,
    /// Single-bit mask inside `word`.
    pub(super) bit: u64,
    /// Precomputed fast gate for `cid`.
    pub(super) gate: ClauseFastGate,
}

/// Test whether available sibling edges satisfy a clause's prev/next sibling requirements.
#[inline]
const fn sib_allows(edges: SiblingEdges, gate_flags: GateFlags) -> Flag {
    if (gate_flags.0 & FG_NEEDS_PREV) != 0
        && matches!(edges, SiblingEdges::NoPrev | SiblingEdges::Neither)
    {
        return Flag::Lowered;
    }
    if (gate_flags.0 & FG_NEEDS_NEXT) != 0
        && matches!(edges, SiblingEdges::NoNext | SiblingEdges::Neither)
    {
        return Flag::Lowered;
    }
    Flag::Raised
}

/// Test whether any compiled literal pattern in a disjunction appears in `hay`.
#[inline]
fn any_needle_matches(patterns: &[CompiledNeedle], hay: SourceBytes<'_>) -> Flag {
    for pattern in patterns {
        let matched = match pattern {
            CompiledNeedle::Empty => true,
            CompiledNeedle::Byte(byte) => memchr::memchr(*byte, hay.0).is_some(),
            CompiledNeedle::NonAscii => !hay.0.is_ascii(),
            CompiledNeedle::Finder(_, finder) => finder.is_match(hay.0) == Flag::Raised,
        };
        if matched {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Resolve and cache sibling edges for `root` only when `gate` requires sibling checks.
#[inline]
pub(super) fn resolve_sib_edges<T>(
    tree: &T,
    root: T::Node,
    cache: &mut SiblingEdgesCache,
    gate: ClauseFastGate,
) -> SiblingEdges
where
    T: SyntaxTreeServicePort,
{
    if (gate.flags & (FG_NEEDS_PREV | FG_NEEDS_NEXT)) == 0 {
        return SiblingEdges::Both;
    }
    match *cache {
        SiblingEdgesCache::Known(edges) => edges,
        SiblingEdgesCache::Unchecked => {
            let edges = tree.sibling_edges(root);
            *cache = SiblingEdgesCache::Known(edges);
            edges
        }
    }
}

/// Evaluate fast-gate predicates for a candidate leaf clause without touching dedup state.
#[inline]
pub(super) fn check_leaf_gate<Node>(
    edges: SiblingEdges,
    input: &DecisionDagInput<'_, Node>,
    cid: ClauseId,
    gate: ClauseFastGate,
) -> Flag {
    if gate_is_trivial(gate) == Flag::Raised {
        return Flag::Raised;
    }
    if (gate.flags & FG_HAS_SCOPED_GUARDS) != 0
        && let Some(clause) = input.program.body.clauses.get(cid.0)
        && ((input.active_guards & clause.scoped_guards.req) != clause.scoped_guards.req
            || (input.active_guards & clause.scoped_guards.forbid) != 0)
    {
        return Flag::Lowered;
    }
    let nlen = input.nbytes.0.len();
    if nlen < usize::from(gate.min_len) {
        return Flag::Lowered;
    }
    if (gate.flags & (FG_NEEDS_PREV | FG_NEEDS_NEXT)) != 0
        && sib_allows(edges, GateFlags(gate.flags)) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if gate.needle_a != 0 && nlen <= MAX_INLINE_NEEDLE_SPAN {
        let found = if gate.needle_b != 0 {
            memchr::memchr2(gate.needle_a, gate.needle_b, input.nbytes.0).is_some()
        } else if (gate.flags & FG_NEEDLE_TWICE) != 0 {
            memchr::memchr(gate.needle_a, input.nbytes.0).is_some_and(|pos| {
                input
                    .nbytes
                    .0
                    .get(pos + 1..)
                    .is_some_and(|rest| memchr::memchr(gate.needle_a, rest).is_some())
            })
        } else {
            memchr::memchr(gate.needle_a, input.nbytes.0).is_some()
        };
        if !found {
            return Flag::Lowered;
        }
    }
    if (gate.flags & FG_HAS_MAX_END) != 0 && input.root_facts.span.end.0 > gate.max_end {
        return Flag::Lowered;
    }
    let Some(clause) = input.program.body.clauses.get(cid.0) else {
        return Flag::Lowered;
    };
    if (gate.flags & FG_HAS_FIRST_BYTE) != 0
        && let Some(&byte) = input.nbytes.0.first()
        && byte < 128
        && ascii_mask_contains(&clause.first_byte, byte) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if (gate.flags & FG_HAS_NEEDLES) != 0 && nlen <= MAX_INLINE_NEEDLE_SPAN {
        for RequiredNeedle::AnyOf(patterns) in &clause.root_needles {
            if any_needle_matches(patterns, input.nbytes) == Flag::Lowered {
                return Flag::Lowered;
            }
        }
    }
    Flag::Raised
}

/// Deduplicate and evaluate fast-gate predicates for a candidate leaf clause.
#[inline]
pub(super) fn admit_leaf_gate<Node>(
    state: &mut DecisionDagState,
    edges: SiblingEdges,
    input: &DecisionDagInput<'_, Node>,
    cid: ClauseId,
    gate: ClauseFastGate,
    dedup_gen: DedupGen,
) -> Flag {
    if dedup_gen.0 != 0 {
        if dedup_gen.0 < state.gen_epoch.0 {
            state.dispatched_gen.fill(DedupGen(0));
        }
        state.gen_epoch = dedup_gen;
        let Some(slot) = state.dispatched_gen.get_mut(cid.0) else {
            return Flag::Lowered;
        };
        if *slot == dedup_gen {
            return Flag::Lowered;
        }
        *slot = dedup_gen;
    }
    check_leaf_gate(edges, input, cid, gate)
}

//! Unit proof for `MatcherServicePort`.

use super::factory;
use super::interface::{MatcherServicePort, MatcherSessionServicePort as _};
use super::service::{MatcherService, MatcherSessionService};
use super::types::{
    CachedDirectItem, MatchTarget, NodeStep, PrefixStack, RootTokenCache, TokenRanks,
};
use crate::direct_match::concepts::vm_ir::ops::{VmOp, VmProgram};
use crate::direct_match::schema::hit_slab::HitSlab;
use crate::direct_match::schema::internal::{CompiledPolicy, TokenRootPresence};
use crate::direct_match::schema::{
    ClauseId, CompiledClause, DescendBits, RowStrategy, RuleOrdinal, SourceBytes,
};
use instrumentation::{Instruments as _, Off};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, NodeFacts, NodeLookup,
    NodeOperator, OperatorTag, ScopedDirective, SemanticEdge, SemanticSummaryMask, SiblingEdges,
    SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{LineSpatialFilter, MatchExtent};

struct EmptyTree;

struct EmptyPreorderWalk<'a, V>(&'a EmptyTree, &'a mut V);

impl<'a, V> From<(&'a EmptyTree, &'a mut V)> for EmptyPreorderWalk<'a, V> {
    fn from((tree, visitor): (&'a EmptyTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<u32>> PreorderWalkServicePort for EmptyPreorderWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let EmptyPreorderWalk(_tree, _visitor) = self;
        Ok(())
    }
}

impl SyntaxTreeServicePort for EmptyTree {
    type Node = u32;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = EmptyPreorderWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        0
    }

    fn is_leaf(&self, _node: Self::Node) -> Flag {
        Flag::Raised
    }

    fn node(&self, _node: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: KindBits(1),
            field: FieldCode(0),
            span: ByteSpan {
                start: Offset(0),
                end: Offset(3),
            },
            tag: OperatorTag::Absent,
        }
    }

    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Absent
    }

    fn field_children(&self, _node: Self::Node, _field: FieldCode, _out: &mut Vec<Self::Node>) {}

    fn children(&self, _node: Self::Node, _out: &mut Vec<Self::Node>) {}

    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Neither
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, _out: &mut Vec<SyntaxToken>) {}

    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Lowered
    }

    fn fact(&self, _node: Self::Node, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }

    fn with_fact_bytes<R>(
        &self,
        _node: Self::Node,
        _property: SyntaxProperty,
        _inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        Ok(FactBytesMatch::Absent)
    }

    fn token_fact(
        &self,
        _owner: Self::Node,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }

    fn comments(&self) -> &[RawComment] {
        &[]
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.node(node).kind
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        _span: ByteSpan,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        ryo_language::walk::concepts::syntax_tree::service::collect_span_tokens(
            self, node, selection, out,
        );
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        ryo_language::walk::concepts::syntax_tree::service::collect_file_tokens(
            self, selection, out,
        );
    }

    fn absent_node_mask(
        &self,
    ) -> ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask {
        ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(
        &self,
    ) -> ryo_language::walk::concepts::syntax_tree::schema::TokenKindMasks {
        ryo_language::walk::concepts::syntax_tree::schema::TokenKindMasks::UNSUPPORTED
    }

    fn semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn semantic_edge_with_ancestors(
        &self,
        _node: Self::Node,
        _edge: SemanticEdge,
        _ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }

    fn scoped_directives(&self, _out: &mut Vec<ScopedDirective>) {}

    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut Vec<Self::Node>) {}

    fn flow_region(&self, _node: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Library)
    }

    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}
}

fn check<M>(subject: &M)
where
    M: MatcherServicePort,
{
    let tree = EmptyTree;
    let mut scratch = subject.new_scratch();
    let mut session = M::Session::from((subject, &mut scratch, &tree));
    let root = tree.root();
    let facts = tree.node(root);
    session.begin_node(root, RootTokenCache::Direct);
    let clause = CompiledClause {
        rule: RuleOrdinal(0),
        clause_in_rule: Count(0),
        vm: VmProgram {
            ops: Box::new([VmOp::Emit]),
            joins: Box::new([]),
            needles: Box::new([]),
        },
        root_needles: Box::new([]),
        token_root: TokenRootPresence::NodeOnly,
        line_spatial: LineSpatialFilter::Any,
        spatial_ref: crate::direct_match::schema::internal::ClauseSpatialRef::None,
        anc_count_queries: Box::new([]),
        extent: MatchExtent::Single,
        file_guards: Box::new([]),
        file_or_groups: Box::new([]),
        conditions: Box::new([]),
        or_groups: Box::new([]),
        policy: CompiledPolicy::Unconditional,
        literal_groups: Box::new([]),
        regex_ids: Box::new([]),
        needs_tokens: Flag::Lowered,
        needs_cfg: Flag::Lowered,
        rows: RowStrategy::Scalar,
        uses_index: Flag::Lowered,
        indexed_slots: Box::new([]),
        first_byte: [0; 2],
        root_needs_tokens: Flag::Lowered,
        reuses_root_tokens: Flag::Lowered,
        needs_ancestors: Flag::Lowered,
        exclude_in_root: Flag::Lowered,
        req_node_mask: ryo_language::walk::concepts::syntax_tree::schema::KindMask::EMPTY,
        req_node_mask_any: Flag::Lowered,
        req_token_mask: ryo_language::walk::concepts::syntax_tree::schema::KindMask::EMPTY,
        req_token_mask_any: Flag::Lowered,
        required_node_kinds: Box::new([]),
        required_token_kinds: Box::new([]),
        required_adj_token_kind: crate::direct_match::schema::RequiredAdjacentToken::Any,
        required_semantic: SemanticSummaryMask::EMPTY,
        descend_bits: DescendBits([0; 16]),
        descend_unknown: Flag::Lowered,
        scoped_guards: crate::direct_match::schema::ClauseScopedGuards::EMPTY,
    };
    let mut line_starts = Vec::new();
    let mut extra_ancestors = Vec::new();
    let mut hits = HitSlab::new();
    let mut step = NodeStep {
        source: SourceBytes(b"abc"),
        line_starts: &mut line_starts,
        base_ancestors: &[],
        base_anc_counts: &[],
        extra_ancestors: &mut extra_ancestors,
        line_tokens: &[],
    };
    let mut target = MatchTarget {
        step: &mut step,
        hits: &mut hits,
    };
    session
        .match_root(&mut target, ClauseId(0), root, facts, &clause)
        .expect("trivial emit clause should match");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits.headers()[0].clause, ClauseId(0));
    drop(session);
    assert_eq!(subject.kit().now_ns(), 0);
}

#[test]
fn matcher_emits_root_hit_for_trivial_vm_program() {
    let service = factory::new(Off);
    check(&service);
}

fn trivial_emit_clause() -> CompiledClause {
    CompiledClause {
        rule: RuleOrdinal(0),
        clause_in_rule: Count(0),
        vm: VmProgram {
            ops: Box::new([VmOp::Emit]),
            joins: Box::new([]),
            needles: Box::new([]),
        },
        root_needles: Box::new([]),
        token_root: TokenRootPresence::NodeOnly,
        line_spatial: LineSpatialFilter::Any,
        spatial_ref: crate::direct_match::schema::internal::ClauseSpatialRef::None,
        anc_count_queries: Box::new([]),
        extent: MatchExtent::Single,
        file_guards: Box::new([]),
        file_or_groups: Box::new([]),
        conditions: Box::new([]),
        or_groups: Box::new([]),
        policy: CompiledPolicy::Unconditional,
        literal_groups: Box::new([]),
        regex_ids: Box::new([]),
        needs_tokens: Flag::Lowered,
        needs_cfg: Flag::Lowered,
        rows: RowStrategy::Scalar,
        uses_index: Flag::Lowered,
        indexed_slots: Box::new([]),
        first_byte: [0; 2],
        root_needs_tokens: Flag::Lowered,
        reuses_root_tokens: Flag::Lowered,
        needs_ancestors: Flag::Lowered,
        exclude_in_root: Flag::Lowered,
        req_node_mask: ryo_language::walk::concepts::syntax_tree::schema::KindMask::EMPTY,
        req_node_mask_any: Flag::Lowered,
        req_token_mask: ryo_language::walk::concepts::syntax_tree::schema::KindMask::EMPTY,
        req_token_mask_any: Flag::Lowered,
        required_node_kinds: Box::new([]),
        required_token_kinds: Box::new([]),
        required_adj_token_kind: crate::direct_match::schema::RequiredAdjacentToken::Any,
        required_semantic: SemanticSummaryMask::EMPTY,
        descend_bits: DescendBits([0; 16]),
        descend_unknown: Flag::Lowered,
        scoped_guards: crate::direct_match::schema::ClauseScopedGuards::EMPTY,
    }
}

#[test]
fn matcher_worker_scratch_reuses_buffers_and_hitslab_avoids_per_hit_reallocs() {
    let service = MatcherService::new(Off);
    let mut scratch = service.new_scratch();
    let tree = EmptyTree;
    let root = tree.root();
    let facts = tree.node(root);
    let clause = trivial_emit_clause();

    // 1. Warm worker scratch + flat HitSlab across 256 emitted hits.
    let mut hits = HitSlab::new();
    let mut line_starts = Vec::new();
    let mut extra_ancestors = Vec::new();
    {
        let mut session = MatcherSessionService::from((&service, &mut scratch, &tree));
        session.core.state.anc_pool.reserve(64);
        session.core.state.tuple_buf.reserve(64);
        session.begin_node(root, RootTokenCache::Direct);
        let mut step = NodeStep {
            source: SourceBytes(b"abc"),
            line_starts: &mut line_starts,
            base_ancestors: &[],
            base_anc_counts: &[],
            extra_ancestors: &mut extra_ancestors,
            line_tokens: &[],
        };
        let mut target = MatchTarget {
            step: &mut step,
            hits: &mut hits,
        };
        for _ in 0..256_usize {
            session
                .match_root(&mut target, ClauseId(0), root, facts, &clause)
                .expect("emit hit");
        }
        assert_eq!(hits.len(), 256);
    }

    // 2. Second file session must inherit reclaimed scratch capacities without reallocating,
    // and re-emitting 256 hits into the cleared HitSlab must keep headers/bindings capacities stable.
    let hdr_cap_before = hits.headers.capacity();
    let bind_cap_before = hits.bindings.capacity();
    hits.clear_bounded(2_048, 4_096, 2_048);
    {
        let mut session = MatcherSessionService::from((&service, &mut scratch, &tree));
        assert!(
            session.core.state.anc_pool.capacity() >= 64,
            "MatcherWorkerScratch must reuse anc_pool across sessions"
        );
        assert!(
            session.core.state.tuple_buf.capacity() >= 64,
            "MatcherWorkerScratch must reuse tuple_buf across sessions"
        );
        session.begin_node(root, RootTokenCache::Direct);
        let mut step = NodeStep {
            source: SourceBytes(b"abc"),
            line_starts: &mut line_starts,
            base_ancestors: &[],
            base_anc_counts: &[],
            extra_ancestors: &mut extra_ancestors,
            line_tokens: &[],
        };
        let mut target = MatchTarget {
            step: &mut step,
            hits: &mut hits,
        };
        for _ in 0..256_usize {
            session
                .match_root(&mut target, ClauseId(0), root, facts, &clause)
                .expect("second pass emit hit");
        }
    }
    assert_eq!(hits.len(), 256);
    assert_eq!(
        hits.headers.capacity(),
        hdr_cap_before,
        "pre-warmed HitSlab must emit 256 hits with zero header reallocations"
    );
    assert_eq!(
        hits.bindings.capacity(),
        bind_cap_before,
        "pre-warmed HitSlab must emit 256 hits with zero binding reallocations"
    );
}

#[test]
fn memo_eviction_and_worker_map_retain_caps_stay_bounded() {
    use super::constants::{
        FIELD_COUNTS_RETAIN_CAP, MEMO_MAX_ENTRIES, MEMO_RETAIN_CAP, SIBLING_BUCKETS_RETAIN_CAP,
    };
    use super::types::{KeyHash, SiblingBucket};
    use crate::direct_match::concepts::vm_ir::schema::EdgeId;
    use crate::direct_match::schema::NodeIdentity;

    let service = MatcherService::new(Off);
    let mut scratch = service.new_scratch();
    let tree = EmptyTree;
    {
        let mut session = MatcherSessionService::from((&service, &mut scratch, &tree));
        for idx in 0..80_000_u32 {
            session.core.state.maybe_evict_memos();
            let slot = session
                .core
                .state
                .intern_memo_node(idx)
                .expect("intern memo node");
            let id = NodeIdentity {
                start: Offset(idx),
                end: Offset(idx + 1),
                kind: KindBits(1),
            };
            session
                .core
                .state
                .anc_probe_memo
                .extend([((EdgeId(1), id), (slot, Flag::Raised))]);
            assert!(session.core.state.anc_probe_memo.len() <= MEMO_MAX_ENTRIES);
            assert!(session.core.state.memo_nodes.len() <= MEMO_MAX_ENTRIES);
        }
        for idx in 0..2_048_u64 {
            session.core.state.sibling_index.slots[0]
                .buckets
                .extend([(KeyHash(idx), SiblingBucket::One(Count(0)))]);
        }
        for idx in 0..128_u16 {
            session
                .core
                .state
                .field_counts
                .extend([(FieldCode(idx), 1)]);
        }
    }
    // Re-opening a session after a mega-file must inherit tightly capped hash maps (avoiding 64 KB clears).
    let next_session = MatcherSessionService::from((&service, &mut scratch, &tree));
    assert!(
        next_session.core.state.sibling_index.slots[0]
            .buckets
            .capacity()
            <= SIBLING_BUCKETS_RETAIN_CAP * 2,
        "sibling_buckets must shrink after giant object literal"
    );
    assert!(
        next_session.core.state.field_counts.capacity() <= FIELD_COUNTS_RETAIN_CAP * 2,
        "field_counts must shrink after wide node"
    );
    assert!(
        next_session.core.state.anc_probe_memo.capacity() <= MEMO_RETAIN_CAP * 2,
        "anc_probe_memo must shrink between files"
    );
}

#[test]
fn prior_extrema_mixed_view_index_skips_each_trivia_run() {
    let mut items = Vec::<CachedDirectItem<u32>>::new();
    for idx in 0..16_384_usize {
        let significance = if idx == 1 || idx == 8192 {
            TokenSignificance::Significant
        } else {
            TokenSignificance::Trivia
        };
        let offset = u32::try_from(idx).expect("fixture fits");
        let token = SyntaxToken {
            kind: KindBits(1),
            field: FieldCode(0),
            span: ByteSpan {
                start: Offset(offset),
                end: Offset(offset + 1),
            },
            significance,
        };
        items.push(CachedDirectItem::token_after(&items, token, Count(idx)));
    }
    let mut ranks = TokenRanks {
        owners: FxHashMap::with_hasher(FxBuildHasher),
        locations: Vec::new(),
    };
    let first = ranks.project(0, &items);
    assert_eq!(ranks.locations.len(), 2);
    assert_eq!(ranks.locations[0].position, Count(1));
    assert_eq!(ranks.locations[1].position, Count(8192));
    // Thousands of distinct small owners share both growing allocations.
    let mut growths = 0;
    for owner in 2..4098 {
        let before = (ranks.locations.capacity(), ranks.owners.capacity());
        let range = ranks.project(owner, &items[..2]);
        assert_eq!(ranks.owners.get(&owner), Some(&range));
        let after = (ranks.locations.capacity(), ranks.owners.capacity());
        growths += usize::from(before != after);
        assert_eq!(ranks.at(range, Count(0)).expect("first").ordinal, Count(1));
        assert_eq!(ranks.at(range, Count(1)), Err(WalkError::Library));
    }
    assert!(growths < 32, "{growths} growths for 4096 projected owners");
    for (pos, _) in items.iter().enumerate() {
        let expect = match pos {
            0..=1 => 0,
            2..=8192 => 2,
            _ => 8193,
        };
        assert_eq!(CachedDirectItem::significant_end(&items[..pos]).0, expect);
    }
    // All subsequent tokens have one identical span. Every rank must still
    // address the full list directly after a long trivia run.
    let empty = SyntaxToken {
        kind: KindBits(1),
        field: FieldCode(0),
        span: ByteSpan {
            start: Offset(16384),
            end: Offset(16384),
        },
        significance: TokenSignificance::Significant,
    };
    for idx in 16_384..32_768 {
        items.push(CachedDirectItem::token_after(&items, empty, Count(idx)));
    }
    let last = ranks.project(1, &items);
    assert_eq!(ranks.at(first, Count(2)), Err(WalkError::Library));
    for idx in 16_384..32_768 {
        let address = ranks.at(last, Count(idx - 16_384 + 2)).expect("projected");
        assert_eq!(address.ordinal, Count(idx));
        assert_eq!(address.position, Count(idx));
    }
}

#[test]
fn prior_extrema_retain_one_shared_prefix_across_sorted_records() -> Result<(), WalkError> {
    let mut stack = PrefixStack::new();
    let items = vec![
        CachedDirectItem::Node {
            node: 0_usize,
            facts: EmptyTree.node(0),
            idx: Count(0)
        };
        4096
    ];
    let view = stack.projection(Count(1), 0, std::cmp::Ordering::Greater, &items)?;
    let scan = view.by_kind.first_mut().expect("one kind");
    let mut name = vec![b'a'; 16_384];
    for idx in 1_u32..=4096 {
        name.truncate(16_384);
        name.extend_from_slice(&idx.to_be_bytes());
        assert_eq!(
            scan.extend(
                view.history,
                Count(usize::try_from(idx).expect("fixture index fits")),
                SourceBytes(&name),
                std::cmp::Ordering::Greater
            )?,
            Flag::Raised
        );
    }
    assert_eq!(scan.records(view.history)?.len(), 4096);
    for idx in [1_u32, 2, 255, 256, 1024, 4096] {
        name.truncate(16_384);
        name.extend_from_slice(&idx.to_be_bytes());
        let end = Count(usize::try_from(idx).expect("fixture fits"));
        assert!(matches!(
            scan.compare(view.history, end, SourceBytes(&name))?,
            FactBytesMatch::Found(std::cmp::Ordering::Equal)
        ));
    }
    assert!(view.history.suffixes.capacity() <= 2 * name.len());
    Ok(())
}

#[test]
fn prior_extrema_reuse_wide_projections_across_owners() -> Result<(), WalkError> {
    let mut stack = PrefixStack::new();
    let items = [CachedDirectItem::Node {
        node: 0_usize,
        facts: EmptyTree.node(0),
        idx: Count(0),
    }; 32];
    let mut name = [b'z'; 257];
    let capacities = |arena: &PrefixStack<usize>| {
        [
            arena.path.capacity(),
            arena.scans.capacity(),
            arena.history.records.capacity(),
            arena.history.suffixes.capacity(),
        ]
    };
    for nested in [false, true] {
        let mut growths = 0;
        for parent in 0_usize..4096 {
            let old = capacities(&stack);
            let depth = if nested { parent + 1 } else { 1 };
            let view =
                stack.projection(Count(depth), parent, std::cmp::Ordering::Greater, &items)?;
            let scan = view.by_kind.first_mut().expect("one kind");
            assert_eq!(scan.records(view.history)?.len(), 0);
            for idx in 0_u8..32 {
                name[256] = idx;
                assert_eq!(
                    scan.extend(
                        view.history,
                        Count(usize::from(idx) + 1),
                        SourceBytes(&name),
                        std::cmp::Ordering::Greater
                    )?,
                    Flag::Raised
                );
            }
            growths += usize::from(old != capacities(&stack));
        }
        if nested {
            assert!(growths < 64, "{growths} arena growths across 4096 depths");
            assert_eq!(stack.path.len(), 4096);
            for parent in (0_usize..4096).rev() {
                let view = stack.projection(
                    Count(parent + 1),
                    parent,
                    std::cmp::Ordering::Greater,
                    &items,
                )?;
                let scan = view.by_kind.first().expect("one kind");
                assert!(matches!(
                    scan.compare(view.history, Count(32), SourceBytes(&name))?,
                    FactBytesMatch::Found(std::cmp::Ordering::Equal)
                ));
            }
        } else {
            assert_eq!(growths, 1);
        }
    }
    Ok(())
}

#[test]
fn prior_extrema_nested_key_builds_reuse_every_direct_view() {
    let service = MatcherService::new(Off);
    let mut scratch = service.new_scratch();
    let tree = EmptyTree;
    let mut session = MatcherSessionService::from((&service, &mut scratch, &tree));
    let lists = &mut session.core.state.direct_items;
    let mut growths = 0;
    for _ in 0_usize..4096 {
        let outer = lists.detach(Count(0));
        let inner = lists.detach(Count(0));
        for group in [inner, outer] {
            let slot = &mut lists.slots[0];
            for view in std::iter::once(&mut slot.active).chain(&mut slot.alternates) {
                let old = view.items.capacity();
                view.items.clear();
                view.items.push(CachedDirectItem::Node {
                    node: 0,
                    facts: tree.node(0),
                    idx: Count(0),
                });
                growths += usize::from(old != view.items.capacity());
            }
            std::mem::swap(&mut slot.active, &mut slot.alternates[1]);
            lists.restore(Count(0), group);
        }
    }
    assert_eq!(growths, 6);
    assert_eq!(lists.spares.len(), 2);
}

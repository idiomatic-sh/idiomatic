//! Fused recursive per-kind `DispatchTrie` builder using unified `KindLut` and `SplitKey` nodes.

use super::super::constants::{
    ARENA_INIT_CAP, PROVEN_BINDING_READS_ZERO, PROVEN_BINDING_VALUE_READS_ZERO,
    PROVEN_EXPRESSION_PURE_ZERO, PROVEN_FLOW_IMPLICIT_RETURN_ZERO, PROVEN_FLOW_REACHABLE_ZERO,
    PROVEN_NUMERIC_EXACT_ZERO, PROVEN_STRING_ESCAPED_ZERO, USED_BINDING_READS_ZERO,
    USED_BINDING_VALUE_READS_ZERO, USED_EXPRESSION_PURE_ZERO, USED_FIRST_BYTE,
    USED_FLOW_IMPLICIT_RETURN_ZERO, USED_FLOW_REACHABLE_ZERO, USED_HAS_SHADOWED,
    USED_NUMERIC_EXACT_ZERO, USED_OP, USED_PARENT, USED_STRING_ESCAPED_ZERO, USED_TAG, USED_TEXT,
    WORD_MASK, WORD_SHIFT,
};
use super::super::types::{
    ActiveFieldEdge, BuildCtx, BuiltTries, ClauseU16, DraftClause, Entry, FieldPick, KindBucket,
    KindCodeKey, ParentKinds, PendingChildSplit, ProvenEdges, ProvenFacts, RarityScore, SplitKind,
    TrieAscent, TrieBuildState, TrieChoice, TrieDepth, TrieMask,
};
use super::{trie_select, trie_splits};
use crate::direct_match::concepts::vm_ir::schema::{ClauseFastGate, TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_ir::trie::{ClauseSet, KindLut, SplitKey, TrieNode};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::ClauseId;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SemanticEdge};
use ryo_language::{Count, Flag, SyntaxProperty};
use ryo_relations::description::types::MultiValuedFields;

/// Builds fused emit and exclude dispatch tries for all syntax kinds in the pack.
pub(super) fn build_all_tries(
    drafts: &[DraftClause],
    emit_by_kind: &[Vec<ClauseId>],
    exclude_by_kind: &[Vec<ClauseId>],
    max_kind: Count,
    node_kinds: KindMask,
    multi_valued_fields: MultiValuedFields,
) -> Result<BuiltTries, DirectCompileError> {
    let clause_count = drafts.len();
    let mut state = TrieBuildState {
        arena: Vec::with_capacity(ARENA_INIT_CAP),
        node_live: Vec::with_capacity(ARENA_INIT_CAP),
        fully_text_indexed: vec![Flag::Lowered; clause_count],
        non_text_path: vec![Flag::Lowered; clause_count],
        seen_leaf: vec![Flag::Lowered; clause_count],
        proven_facts: vec![ProvenFacts(0); clause_count],
        proven_edges: vec![ProvenEdges(0); clause_count],
        overflow: Flag::Lowered,
    };
    let make_entries = |ids: &[ClauseId]| -> Result<Vec<Entry<'_>>, DirectCompileError> {
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            let Some(draft) = drafts.get(id.0) else {
                continue;
            };
            let cid = u16::try_from(id.0)
                .ok()
                .filter(|&val| val < u16::MAX)
                .ok_or(DirectCompileError::InvalidCapture)?;
            let root = &draft.root;
            out.push(Entry {
                cid: ClauseU16(cid),
                root,
                shape: root,
                text_or_op: Flag::Lowered,
                proven_facts: ProvenFacts(0),
                proven_edges: ProvenEdges(0),
                active_field: ActiveFieldEdge::None,
                root_fact_cmp_span: draft.root_fact_cmp_span,
            });
        }
        Ok(out)
    };
    let root_ctx = BuildCtx {
        depth: TrieDepth(0),
        used_mask: TrieMask(0),
        root_used_mask: TrieMask(0),
        used_fields: &[],
        root_used_fields: &[],
        used_bytes: &[],
        max_kind,
        node_kinds,
        multi_valued_fields: &multi_valued_fields,
        in_multi_field: Flag::Lowered,
        ascent: TrieAscent::AtOrBelowRoot,
    };
    let mut kind_tries = Vec::with_capacity(emit_by_kind.len());
    for bucket in emit_by_kind {
        let entries = make_entries(bucket)?;
        kind_tries.push(state.build_node(&entries, root_ctx));
    }
    let mut exclude_kind_tries = Vec::with_capacity(exclude_by_kind.len());
    for bucket in exclude_by_kind {
        let entries = make_entries(bucket)?;
        exclude_kind_tries.push(state.build_node(&entries, root_ctx));
    }
    if state.overflow == Flag::Raised {
        return Err(DirectCompileError::InvalidCapture);
    }
    let fully_text_indexed = state
        .fully_text_indexed
        .iter()
        .zip(&state.non_text_path)
        .map(|(&indexed, &non_text)| {
            if indexed == Flag::Raised && non_text == Flag::Lowered {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        })
        .collect();
    Ok(BuiltTries {
        arena: state.arena,
        node_live: state.node_live,
        kind_tries: kind_tries.into_boxed_slice(),
        exclude_kind_tries: exclude_kind_tries.into_boxed_slice(),
        fully_text_indexed,
        proven_facts: state.proven_facts.into_boxed_slice(),
        proven_edges: state.proven_edges.into_boxed_slice(),
    })
}

/// Pure syntactic zero-valued fact split specifications tried before semantic splits.
const SYNTAX_FACT_ZERO_SPECS: [trie_splits::FactZeroSpec; 3] = [
    trie_splits::FactZeroSpec {
        property: SyntaxProperty::NumericExact,
        used_bit: TrieMask(USED_NUMERIC_EXACT_ZERO),
        proven_bit: ProvenFacts(PROVEN_NUMERIC_EXACT_ZERO),
        pending: PendingChildSplit::NumericExactZero,
    },
    trie_splits::FactZeroSpec {
        property: SyntaxProperty::StringEscaped,
        used_bit: TrieMask(USED_STRING_ESCAPED_ZERO),
        proven_bit: ProvenFacts(PROVEN_STRING_ESCAPED_ZERO),
        pending: PendingChildSplit::StringEscapedZero,
    },
    trie_splits::FactZeroSpec {
        property: SyntaxProperty::ExpressionPure,
        used_bit: TrieMask(USED_EXPRESSION_PURE_ZERO),
        proven_bit: ProvenFacts(PROVEN_EXPRESSION_PURE_ZERO),
        pending: PendingChildSplit::ExpressionPureZero,
    },
];

/// Semantic zero-valued fact split specifications.
const SEMANTIC_FACT_ZERO_SPECS: [trie_splits::FactZeroSpec; 2] = [
    trie_splits::FactZeroSpec {
        property: SyntaxProperty::BindingReads,
        used_bit: TrieMask(USED_BINDING_READS_ZERO),
        proven_bit: ProvenFacts(PROVEN_BINDING_READS_ZERO),
        pending: PendingChildSplit::BindingReadsZero,
    },
    trie_splits::FactZeroSpec {
        property: SyntaxProperty::BindingValueReads,
        used_bit: TrieMask(USED_BINDING_VALUE_READS_ZERO),
        proven_bit: ProvenFacts(PROVEN_BINDING_VALUE_READS_ZERO),
        pending: PendingChildSplit::BindingValueReadsZero,
    },
];

/// Flow-analysis zero-valued fact split specifications tried only after all cheaper splits.
const FLOW_FACT_ZERO_SPECS: [trie_splits::FactZeroSpec; 2] = [
    trie_splits::FactZeroSpec {
        property: SyntaxProperty::FlowReachable,
        used_bit: TrieMask(USED_FLOW_REACHABLE_ZERO),
        proven_bit: ProvenFacts(PROVEN_FLOW_REACHABLE_ZERO),
        pending: PendingChildSplit::FlowReachableZero,
    },
    trie_splits::FactZeroSpec {
        property: SyntaxProperty::FlowImplicitReturn,
        used_bit: TrieMask(USED_FLOW_IMPLICIT_RETURN_ZERO),
        proven_bit: ProvenFacts(PROVEN_FLOW_IMPLICIT_RETURN_ZERO),
        pending: PendingChildSplit::FlowImplicitReturnZero,
    },
];

impl TrieBuildState {
    /// Tries each `FactZeroSpec` in `specs` in order, returning the first built split.
    fn build_fact_zero_group(
        &mut self,
        entries: &[Entry<'_>],
        ctx: BuildCtx<'_>,
        specs: &[trie_splits::FactZeroSpec],
    ) -> TrieChoice {
        for &spec in specs {
            if let TrieChoice::Built(id) =
                trie_splits::build_fact_zero_split(self, entries, ctx, spec)
            {
                return TrieChoice::Built(id);
            }
        }
        TrieChoice::Unbuilt
    }
    /// Appends a trie node and its live clause set to the arena and returns its `TrieId`.
    pub(super) fn alloc(&mut self, node: TrieNode, live: ClauseSet) -> TrieId {
        let Ok(id) = u32::try_from(self.arena.len()) else {
            self.overflow = Flag::Raised;
            return TRIE_EMPTY;
        };
        if id == TRIE_EMPTY.0 {
            self.overflow = Flag::Raised;
            return TRIE_EMPTY;
        }
        self.arena.push(node);
        self.node_live.push(live);
        TrieId(id)
    }

    /// Records provenance flags for every entry reaching a leaf and allocates the leaf node.
    pub(super) fn record_leaf(&mut self, entries: &[Entry<'_>]) -> TrieId {
        if entries.is_empty() {
            return TRIE_EMPTY;
        }
        let mut ids = Vec::with_capacity(entries.len());
        for &entry in entries {
            let idx = usize::from(entry.cid.0);
            ids.push(entry.cid.0);
            let text_target = if entry.text_or_op == Flag::Raised {
                &mut self.fully_text_indexed
            } else {
                &mut self.non_text_path
            };
            if let Some(slot) = text_target.get_mut(idx) {
                *slot = Flag::Raised;
            }
            if let Some(seen) = self.seen_leaf.get_mut(idx) {
                if *seen == Flag::Lowered {
                    *seen = Flag::Raised;
                    if let Some(slot) = self.proven_facts.get_mut(idx) {
                        *slot = entry.proven_facts;
                    }
                    if let Some(slot) = self.proven_edges.get_mut(idx) {
                        *slot = entry.proven_edges;
                    }
                } else {
                    if let Some(slot) = self.proven_facts.get_mut(idx) {
                        slot.0 &= entry.proven_facts.0;
                    }
                    if let Some(slot) = self.proven_edges.get_mut(idx) {
                        slot.0 &= entry.proven_edges.0;
                    }
                }
            }
        }
        ids.sort_unstable();
        ids.dedup();
        if let [cid] = ids.as_slice() {
            let word = *cid >> WORD_SHIFT;
            let bit = 1_u64 << (*cid & u16::from(WORD_MASK));
            let live = ClauseSet {
                word0: word,
                mask0: bit,
                extra: Box::new([]),
            };
            return self.alloc(
                TrieNode::SingleLeaf {
                    cid: *cid,
                    word,
                    bit,
                    gate: ClauseFastGate::empty(),
                },
                live,
            );
        }
        let set = ClauseSet::from(ids);
        self.alloc(TrieNode::Leaf(set.clone()), set)
    }

    /// Attempts to build a tag lookup split when any entry requires a single exact tag.
    fn build_tag_split(&mut self, entries: &[Entry<'_>], ctx: BuildCtx<'_>) -> TrieChoice {
        if (ctx.used_mask.0 & USED_TAG) != 0
            || !entries.iter().any(|entry| entry.shape.tags.len() == 1)
        {
            return TrieChoice::Unbuilt;
        }
        let mut by_tag: FxHashMap<KindCodeKey, Vec<Entry<'_>>> = FxHashMap::default();
        let mut wildcard = Vec::new();
        for &entry in entries {
            if let [only_tag] = entry.shape.tags.as_ref() {
                let mut next = entry;
                if ctx.depth.0 == 1
                    && trie_select::is_node_only_target(entry.root, ctx.node_kinds) == Flag::Raised
                    && let ActiveFieldEdge::Pending {
                        edge_idx,
                        split: PendingChildSplit::Tag,
                    } = entry.active_field
                {
                    next.proven_edges.0 |= 1_u64 << edge_idx.0;
                    next.active_field = ActiveFieldEdge::None;
                }
                by_tag
                    .entry(KindCodeKey(u16::from(*only_tag)))
                    .or_default()
                    .push(next);
            } else {
                wildcard.push(entry);
            }
        }
        let mut buckets: Vec<KindBucket<'_>> = by_tag
            .into_iter()
            .map(|(key, sub_entries)| KindBucket {
                key,
                entries: sub_entries,
            })
            .collect();
        buckets.sort_unstable_by_key(|bucket| bucket.key);
        let next_mask = TrieMask(ctx.used_mask.0 | USED_TAG);
        let next_ctx = BuildCtx {
            used_mask: next_mask,
            root_used_mask: if ctx.depth.0 == 0 {
                next_mask
            } else {
                ctx.root_used_mask
            },
            ..ctx
        };
        let lut = trie_splits::compile_kind_lut(self, buckets, next_ctx, &mut wildcard);
        let wild_id = self.build_node(&wildcard, next_ctx);
        let node_id = if matches!(lut, KindLut::Empty) {
            wild_id
        } else {
            self.alloc(
                TrieNode::Split {
                    key: SplitKey::Tag(lut),
                    wildcard: wild_id,
                },
                trie_select::live_set(entries),
            )
        };
        TrieChoice::Built(node_id)
    }

    /// Attempts to build a direct parent-kind lookup split at root depth.
    fn build_parent_kind_split(&mut self, entries: &[Entry<'_>], ctx: BuildCtx<'_>) -> TrieChoice {
        if ctx.depth.0 != 0
            || (ctx.used_mask.0 & USED_PARENT) != 0
            || !entries.iter().any(|entry| {
                matches!(
                    trie_select::direct_parent_kinds(entry.shape, ctx.max_kind),
                    ParentKinds::Edge { .. }
                )
            })
        {
            return TrieChoice::Unbuilt;
        }
        let mut by_par: Vec<Vec<Entry<'_>>> = vec![Vec::new(); ctx.max_kind.0];
        let mut wildcard = Vec::new();
        for &entry in entries {
            if let ParentKinds::Edge {
                edge_idx,
                kinds,
                fully_proven,
            } = trie_select::direct_parent_kinds(entry.shape, ctx.max_kind)
            {
                let mut proven_edges = entry.proven_edges;
                if fully_proven == Flag::Raised
                    && edge_idx.0 < 64
                    && trie_select::is_node_only_target(entry.root, ctx.node_kinds) == Flag::Raised
                {
                    proven_edges = ProvenEdges(proven_edges.0 | (1_u64 << edge_idx.0));
                }
                let proven = Entry {
                    proven_edges,
                    ..entry
                };
                trie_splits::push_entry_for_kinds(&mut by_par, kinds, proven);
            } else {
                wildcard.push(entry);
            }
        }
        let next_mask = TrieMask(ctx.used_mask.0 | USED_PARENT);
        let next_ctx = BuildCtx {
            used_mask: next_mask,
            root_used_mask: next_mask,
            ..ctx
        };
        let buckets: Vec<KindBucket<'_>> = by_par
            .into_iter()
            .enumerate()
            .filter(|(_, sub)| !sub.is_empty())
            .filter_map(|(kind_idx, sub)| {
                u16::try_from(kind_idx).ok().map(|ku| KindBucket {
                    key: KindCodeKey(ku),
                    entries: sub,
                })
            })
            .collect();
        let mut overflow = Vec::new();
        let lut = trie_splits::compile_kind_lut(self, buckets, next_ctx, &mut overflow);
        for entry in overflow {
            let mut stripped = entry;
            if let ParentKinds::Edge { edge_idx, .. } =
                trie_select::direct_parent_kinds(entry.shape, ctx.max_kind)
                && edge_idx.0 < 64
            {
                stripped.proven_edges =
                    ProvenEdges(stripped.proven_edges.0 & !(1_u64 << edge_idx.0));
            }
            wildcard.push(stripped);
        }
        let wild_id = self.build_node(&wildcard, next_ctx);
        let node_id = if matches!(lut, KindLut::Empty) {
            wild_id
        } else {
            self.alloc(
                TrieNode::Split {
                    key: SplitKey::ParentKind(lut),
                    wildcard: wild_id,
                },
                trie_select::live_set(entries),
            )
        };
        TrieChoice::Built(node_id)
    }

    /// Attempts to reset traversal back to the root node to perform additional root splits.
    fn build_reset_to_root(&mut self, entries: &[Entry<'_>], ctx: BuildCtx<'_>) -> TrieChoice {
        if ctx.depth.0 == 0 || ctx.in_multi_field == Flag::Raised || ctx.root_used_fields.len() >= 3
        {
            return TrieChoice::Unbuilt;
        }
        let reset_entries: Vec<Entry<'_>> = entries
            .iter()
            .map(|&entry| Entry {
                shape: entry.root,
                active_field: ActiveFieldEdge::None,
                ..entry
            })
            .collect();
        let reset_mask = TrieMask(
            ctx.root_used_mask.0 | USED_TAG | USED_TEXT | USED_OP | USED_PARENT | USED_FIRST_BYTE,
        );
        let has_field = matches!(
            trie_select::fields::pick_best_field(
                &reset_entries,
                ctx.root_used_fields,
                ctx.max_kind,
                ctx.node_kinds,
                TrieAscent::AtOrBelowRoot,
                ctx.multi_valued_fields,
            ),
            FieldPick::Field(_)
        );
        let has_root_split = trie_select::has_remaining_root_split(
            &reset_entries,
            reset_mask,
            ctx.max_kind,
            ctx.multi_valued_fields,
        ) == Flag::Raised;
        if !has_field && !has_root_split {
            return TrieChoice::Unbuilt;
        }
        let next_ctx = BuildCtx {
            depth: TrieDepth(0),
            used_mask: reset_mask,
            root_used_mask: reset_mask,
            used_fields: ctx.root_used_fields,
            root_used_fields: ctx.root_used_fields,
            used_bytes: ctx.used_bytes,
            max_kind: ctx.max_kind,
            node_kinds: ctx.node_kinds,
            multi_valued_fields: ctx.multi_valued_fields,
            in_multi_field: Flag::Lowered,
            ascent: TrieAscent::AtOrBelowRoot,
        };
        let next = self.build_node(&reset_entries, next_ctx);
        TrieChoice::Built(self.alloc(
            TrieNode::ResetToRoot { next },
            trie_select::live_set(entries),
        ))
    }

    /// Recursively compiles a dispatch trie node for `entries` under context `ctx`.
    pub(super) fn build_node(&mut self, entries: &[Entry<'_>], ctx: BuildCtx<'_>) -> TrieId {
        if entries.is_empty() {
            return TRIE_EMPTY;
        }
        if let TrieChoice::Built(id) = self.build_tag_split(entries, ctx) {
            return id;
        }
        for kind in [SplitKind::Text, SplitKind::Op] {
            if let TrieChoice::Built(id) = trie_splits::build_text_split(self, entries, ctx, kind) {
                return id;
            }
        }
        if let TrieChoice::Built(id) = self.build_parent_kind_split(entries, ctx) {
            return id;
        }
        if let TrieChoice::Built(id) =
            trie_splits::structural::build_first_byte_split(self, entries, ctx)
        {
            return id;
        }
        if let TrieChoice::Built(id) =
            trie_splits::build_text_split(self, entries, ctx, SplitKind::StaticName)
        {
            return id;
        }
        if let TrieChoice::Built(id) = trie_splits::field::build_field_split(self, entries, ctx) {
            return id;
        }
        if let TrieChoice::Built(id) =
            trie_splits::structural::build_child_kind_split(self, entries, ctx)
        {
            return id;
        }
        if let TrieChoice::Built(id) =
            self.build_fact_zero_group(entries, ctx, &SYNTAX_FACT_ZERO_SPECS)
        {
            return id;
        }
        if let TrieChoice::Built(id) = trie_splits::build_has_semantic_edge_split(
            self,
            entries,
            ctx,
            SemanticEdge::Shadowed,
            TrieMask(USED_HAS_SHADOWED),
        ) {
            return id;
        }
        if let TrieChoice::Built(id) =
            self.build_fact_zero_group(entries, ctx, &SEMANTIC_FACT_ZERO_SPECS)
        {
            return id;
        }
        if let TrieChoice::Built(id) = trie_splits::build_fact_cmp_span_split(self, entries, ctx) {
            return id;
        }
        for kind in [
            SplitKind::QualifiedName,
            SplitKind::BindingTarget,
            SplitKind::BindingState,
            SplitKind::BindingKind,
            SplitKind::BindingAccess,
        ] {
            if let TrieChoice::Built(id) = trie_splits::build_text_split(self, entries, ctx, kind) {
                return id;
            }
        }
        if let TrieChoice::Built(id) =
            trie_splits::structural::build_parent_ascend_split(self, entries, ctx)
        {
            return id;
        }
        if let TrieChoice::Built(id) = trie_splits::structural::build_has_byte_split(
            self,
            entries,
            ctx,
            Count(2),
            RarityScore(1),
        ) {
            return id;
        }
        if let TrieChoice::Built(id) =
            self.build_fact_zero_group(entries, ctx, &FLOW_FACT_ZERO_SPECS)
        {
            return id;
        }
        if let TrieChoice::Built(id) = self.build_reset_to_root(entries, ctx) {
            return id;
        }
        self.record_leaf(entries)
    }
}

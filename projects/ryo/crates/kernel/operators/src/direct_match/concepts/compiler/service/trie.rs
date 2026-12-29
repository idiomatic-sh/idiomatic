//! Fused recursive per-kind `DispatchTrie` builder consuming single-IR `DagAtom`s exhaustively.

use super::super::constants::{
    ARENA_INIT_CAP, USED_BINDING_READS_ZERO, USED_BINDING_VALUE_READS_ZERO,
    USED_EXPRESSION_PURE_ZERO, USED_FLOW_IMPLICIT_RETURN_ZERO, USED_FLOW_REACHABLE_ZERO,
    USED_HAS_SHADOWED, USED_NUMERIC_EXACT_ZERO, USED_STRING_ESCAPED_ZERO, WORD_MASK, WORD_SHIFT,
};
use super::super::types::{
    BuildCtx, BuiltTries, ClauseU16, DraftClause, Entry, FieldBindNode, LeafBindingRecord,
    LeafEntryBinding, NO_FIELD_BIND, RarityScore, SplitKind, TrieAscent, TrieBuildState,
    TrieChoice, TrieDepth, TrieMask,
};
use super::dag_ir::ClauseIr;
use super::trie_splits;
use crate::direct_match::concepts::vm_ir::schema::{ClauseFastGate, TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_ir::trie::{ClauseSet, MultiLeafData, TrieNode};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::ClauseId;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SemanticEdge};
use ryo_language::{Count, Flag, SyntaxProperty};
use ryo_relations::description::types::{BindingTargetSource, MultiValuedFields};

/// Bundled inputs for [`build_all_tries`].
#[derive(Clone, Copy)]
pub(super) struct TrieBuildInputs<'a> {
    /// Draft clauses compiled from raw pack plans.
    pub(super) drafts: &'a [DraftClause],
    /// Single-IR clauses lowered once by `dag_ir::lower_drafts_to_ir`.
    pub(super) clause_irs: &'a [ClauseIr],
    /// Emit node/element clauses indexed by root syntax kind.
    pub(super) emit_by_kind: &'a [Vec<ClauseId>],
    /// Exclude node/element clauses indexed by root syntax kind.
    pub(super) exclude_by_kind: &'a [Vec<ClauseId>],
    /// Exclusive upper bound on grammar kind codes.
    pub(super) max_kind: Count,
    /// Mask of AST node-only kinds.
    pub(super) node_kinds: KindMask,
    /// Provider multi-valued field capability contract.
    pub(super) multi_valued_fields: MultiValuedFields,
    /// Provider binding-target representation capability.
    pub(super) binding_target_source: BindingTargetSource,
}

/// Build initial root-level trie entries for a single kind bucket `ids`.
fn make_bucket_entries<'a>(
    ids: &[ClauseId],
    drafts: &'a [DraftClause],
    clause_irs: &'a [ClauseIr],
) -> Result<Vec<Entry<'a>>, DirectCompileError> {
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        let (Some(draft), Some(ir)) = (drafts.get(id.0), clause_irs.get(id.0)) else {
            continue;
        };
        let cid = u16::try_from(id.0)
            .ok()
            .filter(|&val| val < u16::MAX)
            .ok_or(DirectCompileError::InvalidCapture)?;
        let (node_idx, atoms_rem, raw_shape) = match ir {
            ClauseIr::Node(node_ir) => {
                let Some(root_ir) = node_ir.nodes.first() else {
                    return Err(DirectCompileError::InvalidCapture);
                };
                (0_u16, root_ir.all_atoms_mask(), &root_ir.vm_shape)
            }
            ClauseIr::Passthrough { .. } => (u16::MAX, 0_u64, &draft.root),
        };
        out.push(Entry {
            cid: ClauseU16(cid),
            ir,
            raw_shape,
            node_idx,
            atoms_rem,
            root_atoms_rem: atoms_rem,
            consumed_fields: 0,
            field_bind_head: NO_FIELD_BIND,
            text_or_op: Flag::Lowered,
            root_fact_cmp_span: draft.root_fact_cmp_span,
        });
    }
    Ok(out)
}

/// Builds fused emit and exclude dispatch tries for all syntax kinds in the pack from [`ClauseIr`].
pub(super) fn build_all_tries(
    inputs: &TrieBuildInputs<'_>,
) -> Result<BuiltTries, DirectCompileError> {
    let TrieBuildInputs {
        drafts,
        clause_irs,
        emit_by_kind,
        exclude_by_kind,
        max_kind,
        node_kinds,
        multi_valued_fields,
        binding_target_source,
    } = *inputs;
    let clause_count = drafts.len();
    let mut state = TrieBuildState {
        arena: Vec::with_capacity(ARENA_INIT_CAP),
        node_live: Vec::with_capacity(ARENA_INIT_CAP),
        fully_text_indexed: vec![Flag::Lowered; clause_count],
        non_text_path: vec![Flag::Lowered; clause_count],
        field_bindings: Vec::with_capacity(ARENA_INIT_CAP),
        leaf_bindings: Vec::with_capacity(ARENA_INIT_CAP),
        overflow: Flag::Lowered,
        unconsumed_atom_bug: Flag::Lowered,
    };
    let make_entries = |ids: &[ClauseId]| make_bucket_entries(ids, drafts, clause_irs);
    let root_ctx = BuildCtx {
        depth: TrieDepth(0),
        trail_len: 1,
        used_mask: TrieMask(0),
        root_used_mask: TrieMask(0),
        used_fields: &[],
        root_used_fields: &[],
        used_bytes: &[],
        max_kind,
        node_kinds,
        multi_valued_fields: &multi_valued_fields,
        binding_target_source,
        in_multi_field: Flag::Lowered,
        after_child_kind: Flag::Lowered,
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
    if state.overflow == Flag::Raised || state.unconsumed_atom_bug == Flag::Raised {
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
        field_bindings: state.field_bindings,
        leaf_bindings: state.leaf_bindings,
    })
}

/// Pure syntactic zero-valued fact split specifications tried before semantic splits.
const SYNTAX_FACT_ZERO_SPECS: [trie_splits::FactZeroSpec; 3] = [
    trie_splits::FactZeroSpec {
        property: SyntaxProperty::NumericExact,
        used_bit: TrieMask(USED_NUMERIC_EXACT_ZERO),
    },
    trie_splits::FactZeroSpec {
        property: SyntaxProperty::StringEscaped,
        used_bit: TrieMask(USED_STRING_ESCAPED_ZERO),
    },
    trie_splits::FactZeroSpec {
        property: SyntaxProperty::ExpressionPure,
        used_bit: TrieMask(USED_EXPRESSION_PURE_ZERO),
    },
];

/// Semantic zero-valued fact split specifications.
const SEMANTIC_FACT_ZERO_SPECS: [trie_splits::FactZeroSpec; 2] = [
    trie_splits::FactZeroSpec {
        property: SyntaxProperty::BindingReads,
        used_bit: TrieMask(USED_BINDING_READS_ZERO),
    },
    trie_splits::FactZeroSpec {
        property: SyntaxProperty::BindingValueReads,
        used_bit: TrieMask(USED_BINDING_VALUE_READS_ZERO),
    },
];

/// Flow-analysis zero-valued fact split specifications tried only after all cheaper splits.
const FLOW_FACT_ZERO_SPECS: [trie_splits::FactZeroSpec; 2] = [
    trie_splits::FactZeroSpec {
        property: SyntaxProperty::FlowReachable,
        used_bit: TrieMask(USED_FLOW_REACHABLE_ZERO),
    },
    trie_splits::FactZeroSpec {
        property: SyntaxProperty::FlowImplicitReturn,
        used_bit: TrieMask(USED_FLOW_IMPLICIT_RETURN_ZERO),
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

    /// Reserves an arena slot with a placeholder before building child subtrees.
    pub(super) fn alloc_placeholder(&mut self, live: ClauseSet) -> TrieId {
        self.alloc(TrieNode::ResetToRoot { next: TRIE_EMPTY }, live)
    }

    /// Overwrites a previously reserved arena slot with its finalized `TrieNode`.
    pub(super) fn set_node(&mut self, id: TrieId, node: TrieNode) {
        if let Ok(idx) = usize::try_from(id.0)
            && let Some(slot) = self.arena.get_mut(idx)
        {
            *slot = node;
        }
    }

    /// Appends one entered `DagFieldRef` trail binding to `self.field_bindings`.
    pub(super) fn push_field_bind(&mut self, node: FieldBindNode) -> u32 {
        let Ok(idx) = u32::try_from(self.field_bindings.len()) else {
            return NO_FIELD_BIND;
        };
        if idx == NO_FIELD_BIND {
            return NO_FIELD_BIND;
        }
        self.field_bindings.push(node);
        idx
    }

    /// Records finalized field bindings for every entry reaching a leaf and allocates the leaf node.
    pub(super) fn record_leaf(&mut self, entries: &[Entry<'_>]) -> TrieId {
        if entries.is_empty() {
            return TRIE_EMPTY;
        }
        let mut ids = Vec::with_capacity(entries.len());
        let mut leaf_entries: Vec<LeafEntryBinding> = Vec::with_capacity(entries.len());
        for &entry in entries {
            if matches!(entry.ir, ClauseIr::Node(_))
                && (entry.atoms_rem != 0 || entry.root_atoms_rem != 0)
            {
                self.unconsumed_atom_bug = Flag::Raised;
            }
            let idx = usize::from(entry.cid.0);
            ids.push(entry.cid.0);
            leaf_entries.push(LeafEntryBinding {
                cid: entry.cid.0,
                consumed_fields: entry.consumed_fields,
                field_bind_head: entry.field_bind_head,
            });
            let text_target = if entry.text_or_op == Flag::Raised {
                &mut self.fully_text_indexed
            } else {
                &mut self.non_text_path
            };
            if let Some(slot) = text_target.get_mut(idx) {
                *slot = Flag::Raised;
            }
        }
        ids.sort_unstable();
        ids.dedup();
        leaf_entries.sort_unstable_by_key(|item| item.cid);
        leaf_entries.dedup_by_key(|item| item.cid);
        let leaf_id = if let [cid] = ids.as_slice() {
            let word = *cid >> WORD_SHIFT;
            let bit = 1_u64 << (*cid & u16::from(WORD_MASK));
            let live = ClauseSet {
                word0: word,
                mask0: bit,
                extra: Box::new([]),
            };
            self.alloc(
                TrieNode::SingleLeaf {
                    cid: *cid,
                    word,
                    bit,
                    gate: ClauseFastGate::empty(),
                },
                live,
            )
        } else {
            let set = ClauseSet::from(ids);
            self.alloc(TrieNode::Leaf(MultiLeafData::plain(set.clone())), set)
        };
        if leaf_id != TRIE_EMPTY {
            self.leaf_bindings.push(LeafBindingRecord {
                leaf_id,
                entries: leaf_entries.into_boxed_slice(),
            });
        }
        leaf_id
    }

    /// Compiles a dispatch trie node for `entries` under context `ctx`.
    pub(super) fn build_node(&mut self, entries: &[Entry<'_>], ctx: BuildCtx<'_>) -> TrieId {
        if entries.is_empty() {
            return TRIE_EMPTY;
        }
        if let TrieChoice::Built(id) = trie_splits::root::build_tag_split(self, entries, ctx) {
            return id;
        }
        for kind in [SplitKind::Text, SplitKind::Op] {
            if let TrieChoice::Built(id) = trie_splits::build_text_split(self, entries, ctx, kind) {
                return id;
            }
        }
        if let TrieChoice::Built(id) =
            trie_splits::build_not_in_split(self, entries, ctx, trie_splits::NotInSplitKind::Text)
        {
            return id;
        }
        if let TrieChoice::Built(id) =
            trie_splits::root::build_parent_kind_split(self, entries, ctx)
        {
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
        for kind in [
            trie_splits::NotInSplitKind::StaticName,
            trie_splits::NotInSplitKind::StringDecoded,
        ] {
            if let TrieChoice::Built(id) = trie_splits::build_not_in_split(self, entries, ctx, kind)
            {
                return id;
            }
        }
        if let TrieChoice::Built(id) = trie_splits::regex_and_child::build_scoped_guards_split(
            self,
            entries,
            ctx,
            trie_splits::regex_and_child::ScopedGuardSplitMode::UniformOnly,
        ) {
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
        self.build_fact_and_tail_node(entries, ctx)
    }

    /// Compiles fact, semantic, parent-ascent, scoped-guard, regex, child-scan, exhaustive drain, and reset splits.
    fn build_fact_and_tail_node(&mut self, entries: &[Entry<'_>], ctx: BuildCtx<'_>) -> TrieId {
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
        self.build_tail_splits_and_drain(entries, ctx)
    }

    /// Compiles scoped-guard, regex, child-scan, exhaustive atom drain, field, reset, and leaf nodes.
    fn build_tail_splits_and_drain(&mut self, entries: &[Entry<'_>], ctx: BuildCtx<'_>) -> TrieId {
        if let TrieChoice::Built(id) = trie_splits::regex_and_child::build_scoped_guards_split(
            self,
            entries,
            ctx,
            trie_splits::regex_and_child::ScopedGuardSplitMode::Any,
        ) {
            return id;
        }
        for expect_match in [Flag::Raised, Flag::Lowered] {
            if let TrieChoice::Built(id) = trie_splits::regex_and_child::build_fact_regex_split(
                self,
                entries,
                ctx,
                expect_match,
            ) {
                return id;
            }
        }
        for expect_match in [Flag::Raised, Flag::Lowered] {
            if let TrieChoice::Built(id) = trie_splits::regex_and_child::build_text_regex_split(
                self,
                entries,
                ctx,
                expect_match,
            ) {
                return id;
            }
        }
        for expect_exists in [Flag::Raised, Flag::Lowered] {
            if let TrieChoice::Built(id) = trie_splits::regex_and_child::build_child_fact_scan_split(
                self,
                entries,
                ctx,
                expect_exists,
            ) {
                return id;
            }
        }
        if let TrieChoice::Built(id) =
            trie_splits::drain::drain_remaining_dag_atom(self, entries, ctx)
        {
            return id;
        }
        if let TrieChoice::Built(id) = trie_splits::field::build_field_split(self, entries, ctx) {
            return id;
        }
        if let TrieChoice::Built(id) = trie_splits::root::build_reset_to_root(self, entries, ctx) {
            return id;
        }
        self.record_leaf(entries)
    }
}

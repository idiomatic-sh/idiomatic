//! Final `DirectProgramBody` assembly from lowered clauses, tries, dispatch buckets, and screens.

use super::super::schema::{
    FinalizeInputs, RuleClassInputs, RuleClassification, TokenDispatchPair,
};
use super::super::types::{FlatTokenBuckets, ProgramIdHasher};
use super::{fused_dispatch, pack_slots, scoped_guards, screening_admit, syntax_indep};
use crate::direct_match::concepts::compiler_screening::schema::{
    AdmitTableInputs, AdmitTables, FinishedScopedGuards, ProgramDigest,
};
use crate::direct_match::concepts::compiler_screening::types::BucketScope;
use crate::direct_match::concepts::compiler_vm::schema::ChunkStreamInputs;
use crate::direct_match::concepts::program_ir::schema::{
    BaseAdmitState, FileGuardGroup, TokenRootPresence,
};
use crate::direct_match::concepts::vm_fused::schema::FusedBucket;
use crate::direct_match::concepts::vm_ir::schema::{ClauseFastGate, ClauseId, TrieId};
use crate::direct_match::concepts::vm_trie::schema::{
    ClauseSet, KindLut, SplitKey, TextTrie, TrieNode,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{CompiledClause, DirectProgramBody};
use ryo_language::walk::concepts::syntax_tree::schema::SEMANTIC_SUMMARY_EMPTY;
use ryo_language::{Flag, KindBits};
use ryo_relations::table::types::Count;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// Domain separation salt for the low 64-bit SipHash lane of `program_id`.
const PROGRAM_ID_SALT_LO: u64 = 0x9e37_79b9_7f4a_7c15;
/// Domain separation salt for the high 64-bit SipHash lane of `program_id`.
const PROGRAM_ID_SALT_HI: u64 = 0xbf58_476d_1ce4_e5b9;

impl ProgramIdHasher {
    /// Seeds both SipHash lanes with distinct domain-separation salts.
    fn seed(&mut self) {
        PROGRAM_ID_SALT_LO.hash(&mut self.lo);
        PROGRAM_ID_SALT_HI.hash(&mut self.hi);
    }

    /// Feeds one `ClauseSet` into both SipHash lanes.
    fn hash_clause_set(&mut self, set: &ClauseSet) {
        (set.word0, set.mask0, set.extra.as_ref()).hash(&mut self.lo);
        (set.word0, set.mask0, set.extra.as_ref()).hash(&mut self.hi);
    }

    /// Feeds one `KindLut` into both SipHash lanes.
    fn hash_kind_lut(&mut self, lut: &KindLut) {
        match lut {
            KindLut::Empty => {
                0_u8.hash(&mut self.lo);
                0_u8.hash(&mut self.hi);
            }
            KindLut::One(k0, id0) => {
                (1_u8, k0, id0.0).hash(&mut self.lo);
                (1_u8, k0, id0.0).hash(&mut self.hi);
            }
            KindLut::Two(k0, id0, k1, id1) => {
                (2_u8, k0, id0.0, k1, id1.0).hash(&mut self.lo);
                (2_u8, k0, id0.0, k1, id1.0).hash(&mut self.hi);
            }
            KindLut::Table(table) => {
                let hdr = (
                    3_u8,
                    table.kind_to_slot.as_ref(),
                    table.slots.len(),
                    table.branch_clauses.word0,
                    table.branch_clauses.mask0,
                    table.branch_clauses.extra.as_ref(),
                );
                hdr.hash(&mut self.lo);
                hdr.hash(&mut self.hi);
                for id in &table.slots {
                    id.0.hash(&mut self.lo);
                    id.0.hash(&mut self.hi);
                }
            }
        }
    }

    /// Feeds one `TextTrie` into both SipHash lanes.
    fn hash_text_trie(&mut self, trie: &TextTrie) {
        match trie {
            TextTrie::Empty => {
                0_u8.hash(&mut self.lo);
                0_u8.hash(&mut self.hi);
            }
            TextTrie::One {
                first_byte,
                len,
                id,
                word,
            } => {
                (1_u8, first_byte, len, id.0, word.as_ref()).hash(&mut self.lo);
                (1_u8, first_byte, len, id.0, word.as_ref()).hash(&mut self.hi);
            }
            TextTrie::Small(detail) => {
                (
                    2_u8,
                    detail.len_mask,
                    detail.first_byte,
                    detail.entries.len(),
                )
                    .hash(&mut self.lo);
                (
                    2_u8,
                    detail.len_mask,
                    detail.first_byte,
                    detail.entries.len(),
                )
                    .hash(&mut self.hi);
                for entry in &detail.entries {
                    (entry.first_byte, entry.len, entry.id.0, entry.word.as_ref())
                        .hash(&mut self.lo);
                    (entry.first_byte, entry.len, entry.id.0, entry.word.as_ref())
                        .hash(&mut self.hi);
                }
            }
            TextTrie::Hash(detail) => {
                let hdr = (
                    3_u8,
                    detail.min_len,
                    detail.max_len,
                    detail.len_mask,
                    detail.first_byte,
                    detail.last_byte,
                    detail.map.len(),
                    detail.branch_clauses.word0,
                    detail.branch_clauses.mask0,
                    detail.branch_clauses.extra.as_ref(),
                );
                hdr.hash(&mut self.lo);
                hdr.hash(&mut self.hi);
                let mut sum_lo = 0_u64;
                let mut xor_hi = 0_u64;
                for (word, id) in &detail.map {
                    let mut h_lo = DefaultHasher::new();
                    (PROGRAM_ID_SALT_LO, word.as_ref(), id.0).hash(&mut h_lo);
                    sum_lo = sum_lo.wrapping_add(h_lo.finish());
                    let mut h_hi = DefaultHasher::new();
                    (PROGRAM_ID_SALT_HI, word.as_ref(), id.0).hash(&mut h_hi);
                    xor_hi ^= h_hi.finish();
                }
                (sum_lo, xor_hi).hash(&mut self.lo);
                (sum_lo, xor_hi).hash(&mut self.hi);
            }
        }
    }

    /// Feeds one `TrieNode`'s structural branch targets and clause sets into both SipHash lanes.
    fn hash_trie_node(&mut self, node: &TrieNode) {
        match node {
            TrieNode::SingleLeaf { cid, .. } => {
                (0_u8, cid).hash(&mut self.lo);
                (0_u8, cid).hash(&mut self.hi);
            }
            TrieNode::DirectLeaf(data) => {
                (1_u8, data.cid, data.plan_id).hash(&mut self.lo);
                (1_u8, data.cid, data.plan_id).hash(&mut self.hi);
            }
            TrieNode::ResumeLeaf(data) => {
                (2_u8, data.cid, data.spec_id).hash(&mut self.lo);
                (2_u8, data.cid, data.spec_id).hash(&mut self.hi);
            }
            TrieNode::Leaf(data) => {
                (3_u8, data.overrides_start, data.overrides_len).hash(&mut self.lo);
                (3_u8, data.overrides_start, data.overrides_len).hash(&mut self.hi);
                self.hash_clause_set(&data.clauses);
            }
            TrieNode::Split { key, wildcard } => {
                (4_u8, wildcard.0).hash(&mut self.lo);
                (4_u8, wildcard.0).hash(&mut self.hi);
                match key {
                    SplitKey::FactZero { next, .. }
                    | SplitKey::FactCmpSpan { next, .. }
                    | SplitKey::HasSemanticEdge { next, .. }
                    | SplitKey::HasByte { next, .. }
                    | SplitKey::NotInText { next, .. }
                    | SplitKey::NotInStaticName { next, .. }
                    | SplitKey::NotInStringDecoded { next, .. } => {
                        (10_u8, next.0).hash(&mut self.lo);
                        (10_u8, next.0).hash(&mut self.hi);
                    }
                    SplitKey::FactRegex(split) => {
                        (11_u8, split.next.0).hash(&mut self.lo);
                        (11_u8, split.next.0).hash(&mut self.hi);
                    }
                    SplitKey::TextRegex(split) => {
                        (12_u8, split.next.0).hash(&mut self.lo);
                        (12_u8, split.next.0).hash(&mut self.hi);
                    }
                    SplitKey::ScopedGuards(split) => {
                        (13_u8, split.next.0, split.req, split.forbid).hash(&mut self.lo);
                        (13_u8, split.next.0, split.req, split.forbid).hash(&mut self.hi);
                    }
                    SplitKey::BindingState(table) => {
                        14_u8.hash(&mut self.lo);
                        14_u8.hash(&mut self.hi);
                        for id in table.as_slice() {
                            id.0.hash(&mut self.lo);
                            id.0.hash(&mut self.hi);
                        }
                    }
                    SplitKey::BindingAccess(table) => {
                        15_u8.hash(&mut self.lo);
                        15_u8.hash(&mut self.hi);
                        for id in table.as_slice() {
                            id.0.hash(&mut self.lo);
                            id.0.hash(&mut self.hi);
                        }
                    }
                    SplitKey::Text(trie)
                    | SplitKey::StaticName(trie)
                    | SplitKey::QualifiedName(trie)
                    | SplitKey::BindingKind(trie)
                    | SplitKey::BindingTargetText(trie)
                    | SplitKey::BindingTarget(trie)
                    | SplitKey::Op(trie) => {
                        16_u8.hash(&mut self.lo);
                        16_u8.hash(&mut self.hi);
                        self.hash_text_trie(trie);
                    }
                    SplitKey::Tag(lut) | SplitKey::ParentKind(lut) => {
                        17_u8.hash(&mut self.lo);
                        17_u8.hash(&mut self.hi);
                        self.hash_kind_lut(lut);
                    }
                    SplitKey::FirstByte(fb) => {
                        (18_u8, fb.lut.as_slice(), fb.non_ascii.0, fb.buckets.len())
                            .hash(&mut self.lo);
                        (18_u8, fb.lut.as_slice(), fb.non_ascii.0, fb.buckets.len())
                            .hash(&mut self.hi);
                        for id in &fb.buckets {
                            id.0.hash(&mut self.lo);
                            id.0.hash(&mut self.hi);
                        }
                        self.hash_clause_set(&fb.branch_clauses);
                    }
                }
            }
            TrieNode::Field {
                field,
                by_kind,
                any_kind,
                absent,
                multi_only,
                wildcard,
                ..
            } => {
                let hdr = (5_u8, field, any_kind.0, absent.0, multi_only.0, wildcard.0);
                hdr.hash(&mut self.lo);
                hdr.hash(&mut self.hi);
                self.hash_kind_lut(by_kind);
            }
            TrieNode::Parent {
                by_kind, wildcard, ..
            } => {
                (6_u8, wildcard.0).hash(&mut self.lo);
                (6_u8, wildcard.0).hash(&mut self.hi);
                self.hash_kind_lut(by_kind);
            }
            TrieNode::ChildKind { by_kind, wildcard } => {
                (7_u8, wildcard.0).hash(&mut self.lo);
                (7_u8, wildcard.0).hash(&mut self.hi);
                self.hash_kind_lut(by_kind);
            }
            TrieNode::ChildFactScan(scan) => {
                (8_u8, scan.next.0, scan.wildcard.0).hash(&mut self.lo);
                (8_u8, scan.next.0, scan.wildcard.0).hash(&mut self.hi);
            }
            TrieNode::ResetToRoot { next } => {
                (9_u8, next.0).hash(&mut self.lo);
                (9_u8, next.0).hash(&mut self.hi);
            }
        }
    }

    /// Feeds a slice of `ClauseId`s into both SipHash lanes.
    fn feed_clause_ids(&mut self, ids: &[ClauseId]) {
        for &cid in ids {
            cid.0.hash(&mut self.lo);
            cid.0.hash(&mut self.hi);
        }
    }

    /// Feeds all fields of `BaseAdmitState` and `file_guard_groups` into both SipHash lanes.
    fn feed_base_admit(&mut self, base: &BaseAdmitState, file_guard_groups: &[FileGuardGroup]) {
        let meta = (
            base.kind_count.0,
            base.trie_word_count.0,
            base.descend_words,
            base.any_unscreened == Flag::Raised,
            base.always_flags,
            base.always_file_descend.0,
        );
        meta.hash(&mut self.lo);
        meta.hash(&mut self.hi);
        for bits in &base.descend_pool {
            bits.0.hash(&mut self.lo);
            bits.0.hash(&mut self.hi);
        }
        for act in &base.activations {
            let row = (
                act.clause.0,
                act.rule,
                act.descend_idx,
                act.flags,
                act.trie_start,
                act.trie_len,
                act.kind_start,
                act.kind_len,
                act.root_needs_tokens == Flag::Raised,
                act.reuses_root_tokens == Flag::Raised,
            );
            row.hash(&mut self.lo);
            row.hash(&mut self.hi);
        }
        let slices = (
            base.emit_clause_bits.as_ref(),
            base.always_emit_bits.as_ref(),
            base.delta_kinds.as_ref(),
            base.flat_lit_groups.as_ref(),
            base.flat_lit_ids.as_ref(),
            base.flat_regex_ids.as_ref(),
            base.node_screen_bits.as_ref(),
            base.token_screen_bits.as_ref(),
            base.semantic_screen_bits.as_ref(),
            base.binding_root_bits.as_ref(),
            base.ast_clause_bits.as_ref(),
        );
        slices.hash(&mut self.lo);
        slices.hash(&mut self.hi);
        for tw in &base.delta_trie_words {
            (tw.word, tw.mask).hash(&mut self.lo);
            (tw.word, tw.mask).hash(&mut self.hi);
        }
        for bw in &base.always_trie_live {
            bw.0.hash(&mut self.lo);
            bw.0.hash(&mut self.hi);
        }
        for kf in &base.always_kind_flags {
            kf.0.hash(&mut self.lo);
            kf.0.hash(&mut self.hi);
        }
        for kt in &base.always_kind_tok_counts {
            kt.0.hash(&mut self.lo);
            kt.0.hash(&mut self.hi);
        }
        for &flag in &base.always_rule_has_emit {
            (flag == Flag::Raised).hash(&mut self.lo);
            (flag == Flag::Raised).hash(&mut self.hi);
        }
        for &cid in &base.exclude_deltas {
            cid.0.hash(&mut self.lo);
            cid.0.hash(&mut self.hi);
        }
        for group in file_guard_groups {
            (group.representative.0, group.members.len()).hash(&mut self.lo);
            (group.representative.0, group.members.len()).hash(&mut self.hi);
            self.feed_clause_ids(&group.members);
        }
    }

    /// Feeds root `kind_tries`, `exclude_kind_tries`, and the full `trie_arena` into both SipHash lanes.
    fn feed_tries(
        &mut self,
        kind_tries: &[TrieId],
        exclude_kind_tries: &[TrieId],
        trie_arena: &[TrieNode],
    ) {
        (kind_tries.len(), exclude_kind_tries.len(), trie_arena.len()).hash(&mut self.lo);
        (kind_tries.len(), exclude_kind_tries.len(), trie_arena.len()).hash(&mut self.hi);
        for id in kind_tries {
            id.0.hash(&mut self.lo);
            id.0.hash(&mut self.hi);
        }
        for id in exclude_kind_tries {
            id.0.hash(&mut self.lo);
            id.0.hash(&mut self.hi);
        }
        for node in trie_arena {
            self.hash_trie_node(node);
        }
    }

    /// Finalizes the non-zero 128-bit program identity digest.
    fn finish(self) -> ProgramDigest {
        ProgramDigest([self.lo.finish() | 1, self.hi.finish()])
    }
}

impl FlatTokenBuckets {
    /// Appends `id` to every syntax kind bucket listed in `kinds`.
    fn push_kinds(&mut self, id: ClauseId, kinds: &[KindBits]) {
        for &kind in kinds {
            if let Some(bucket) = self.by_kind.get_mut(usize::from(u16::from(kind))) {
                bucket.push(id);
            }
        }
    }
}

/// Builds per-kind and wildcard flat token-root fused dispatch buckets.
fn build_flat_token_dispatch(
    clauses: &[CompiledClause],
    fast_gates: &[ClauseFastGate],
    max_kind: Count,
) -> Result<TokenDispatchPair, DirectCompileError> {
    let mut flat = FlatTokenBuckets {
        by_kind: vec![Vec::new(); max_kind.0],
        any: Vec::with_capacity(clauses.len()),
    };
    for (idx, clause) in clauses.iter().enumerate() {
        if let TokenRootPresence::Token(tr) = &clause.token_root
            && tr.flat_scope == Flag::Raised
        {
            if tr.kinds.is_empty() {
                flat.any.push(ClauseId(idx));
            } else {
                flat.push_kinds(ClauseId(idx), &tr.kinds);
            }
        }
    }
    let by_kind: Box<[FusedBucket]> = flat
        .by_kind
        .iter()
        .map(|bucket| {
            fused_dispatch::build_fused_bucket(
                clauses,
                fast_gates,
                bucket,
                BucketScope::KindIndexed,
            )
        })
        .collect::<Result<Box<[_]>, _>>()?;
    let any =
        fused_dispatch::build_fused_bucket(clauses, fast_gates, &flat.any, BucketScope::Unkinded)?;
    Ok(TokenDispatchPair { by_kind, any })
}

/// Builds per-kind and wildcard AST-owned (non-flat) token-root fused dispatch buckets.
fn build_node_token_dispatch(
    clauses: &[CompiledClause],
    fast_gates: &[ClauseFastGate],
    tok_by_kind: &[Vec<ClauseId>],
    any_tok: &[ClauseId],
) -> Result<TokenDispatchPair, DirectCompileError> {
    let by_kind: Box<[FusedBucket]> = tok_by_kind
        .iter()
        .map(|bucket| {
            fused_dispatch::build_fused_bucket(
                clauses,
                fast_gates,
                bucket,
                BucketScope::KindIndexed,
            )
        })
        .collect::<Result<Box<[_]>, _>>()?;
    let any =
        fused_dispatch::build_fused_bucket(clauses, fast_gates, any_tok, BucketScope::Unkinded)?;
    Ok(TokenDispatchPair { by_kind, any })
}

/// Collects ordinals of all clauses whose root element is a token root.
fn collect_token_root_clauses(clauses: &[CompiledClause]) -> Box<[ClauseId]> {
    clauses
        .iter()
        .enumerate()
        .filter_map(|(idx, cl)| {
            matches!(cl.token_root, TokenRootPresence::Token(_)).then_some(ClauseId(idx))
        })
        .collect()
}

/// Compute per-rule syntax-independence and chunk-streaming flags for the compiled pack.
fn classify_rules(inputs: &RuleClassInputs<'_>) -> RuleClassification {
    let syntax_independent = syntax_indep::compute_syntax_independent_rules(
        inputs.rule_count,
        inputs.clauses,
        &inputs.buckets.file_clauses,
        &inputs.buckets.line_clauses,
        &inputs.buckets.rule_exclude_clauses,
    );
    let chunk_streamable = syntax_indep::compute_chunk_streamable_rules(&ChunkStreamInputs {
        rule_count: inputs.rule_count,
        clauses: inputs.clauses,
        slot0_only_on_root: inputs.slot0_only_on_root,
        binding_root_clauses: &inputs.buckets.binding_root_clauses,
        file_clauses: &inputs.buckets.file_clauses,
        line_dispatch: &inputs.line_buckets.current,
        line_prev_dispatch: &inputs.line_buckets.prev,
        line_next_dispatch: &inputs.line_buckets.next,
        rule_exclude_clauses: &inputs.buckets.rule_exclude_clauses,
    });
    let any_semantic_summary = if inputs
        .clauses
        .iter()
        .any(|cl| cl.required_semantic != SEMANTIC_SUMMARY_EMPTY)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let has_anc_count_queries = if inputs
        .clauses
        .iter()
        .any(|cl| !cl.anc_count_queries.is_empty())
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    RuleClassification {
        syntax_independent,
        chunk_streamable,
        any_semantic_summary,
        has_anc_count_queries,
    }
}

/// Assemble the final `DirectProgramBody` from lowered clauses, built tries, and screens.
pub(super) fn finalize_program_body(
    inputs: FinalizeInputs,
) -> Result<DirectProgramBody, DirectCompileError> {
    let FinalizeInputs {
        rule_count,
        max_kind,
        mut clauses,
        fast_gates,
        buckets,
        built,
        direct_plans,
        resume_specs,
        slot0_only_on_root,
        screens,
        scoped_guards,
    } = inputs;
    let FinishedScopedGuards {
        guards: scoped_guards,
        kind_masks: scoped_guard_kind_masks,
    } = scoped_guards::finish_catalog(scoped_guards, max_kind);
    let AdmitTables {
        file_guard_groups,
        mut base_admit,
    } = screening_admit::build_admit_tables(&AdmitTableInputs {
        rule_count,
        clauses: &clauses,
        node_live: &built.node_live,
        emit_by_kind: &buckets.emit_by_kind,
        exclude_by_kind: &buckets.exclude_by_kind,
        binding_root_clauses: &buckets.binding_root_clauses,
    })?;
    let mut id_hasher = ProgramIdHasher {
        lo: DefaultHasher::new(),
        hi: DefaultHasher::new(),
    };
    id_hasher.seed();
    id_hasher.feed_base_admit(&base_admit, &file_guard_groups);
    id_hasher.feed_tries(&built.kind_tries, &built.exclude_kind_tries, &built.arena);
    base_admit.program_id = id_hasher.finish().0;
    let token_root_clauses = collect_token_root_clauses(&clauses);
    let spatial_sets = pack_slots::intern_spatial_sets(&mut clauses)?;
    let node_token = build_node_token_dispatch(
        &clauses,
        &fast_gates,
        &buckets.tok_by_kind,
        &buckets.any_tok,
    )?;
    let flat_token = build_flat_token_dispatch(&clauses, &fast_gates, max_kind)?;
    let line_buckets =
        fused_dispatch::build_line_dispatch(&clauses, &fast_gates, &buckets.line_clauses)?;
    let rule_class = classify_rules(&RuleClassInputs {
        rule_count,
        clauses: &clauses,
        slot0_only_on_root: &slot0_only_on_root,
        buckets: &buckets,
        line_buckets: &line_buckets,
    });
    let rule_exclude_clauses = buckets
        .rule_exclude_clauses
        .into_iter()
        .map(Vec::into_boxed_slice)
        .collect();
    Ok(DirectProgramBody {
        clauses: clauses.into_boxed_slice(),
        fast_gates,
        trie_arena: built.arena.into_boxed_slice(),
        direct_plans,
        resume_specs,
        leaf_overrides: Box::new([]),
        kind_tries: built.kind_tries,
        exclude_kind_tries: built.exclude_kind_tries,
        rule_exclude_clauses,
        binding_root_clauses: buckets.binding_root_clauses.into_boxed_slice(),
        any_semantic_summary: rule_class.any_semantic_summary,
        node_token_dispatch: node_token.by_kind,
        node_any_token_dispatch: node_token.any,
        flat_token_dispatch: flat_token.by_kind,
        flat_any_token_dispatch: flat_token.any,
        token_root_clauses,
        file_clauses: buckets.file_clauses.into_boxed_slice(),
        line_dispatch: line_buckets.current,
        line_prev_dispatch: line_buckets.prev,
        line_next_dispatch: line_buckets.next,
        spatial_sets,
        file_guard_groups,
        base_admit,
        directory_gate: screens.directory_gate,
        literal_screen: screens.literal_screen,
        regex_screen: screens.regex_screen,
        comment_grammar: screens.comment_grammar,
        syntax_independent_rules: rule_class.syntax_independent,
        rule_chunk_streamable: rule_class.chunk_streamable,
        has_anc_count_queries: rule_class.has_anc_count_queries,
        scoped_guards,
        scoped_guard_kind_masks: scoped_guard_kind_masks.0,
    })
}

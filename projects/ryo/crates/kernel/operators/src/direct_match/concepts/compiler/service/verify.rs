//! Canonical post-compile `DirectProgram` invariant verifier (zero fallbacks, fail-closed).

use super::super::schema::DispatchBucketDomain;
use super::super::types::{PackedWordIdx, PackedWordMask};
use super::dag_emit_vm_tables;
use crate::direct_match::concepts::compiler_shape::types::ClauseU16;
use crate::direct_match::concepts::program_ir::constants::MAX_VM_REGS;
use crate::direct_match::concepts::program_ir::schema::{ClauseSpatialRef, TokenRootPresence};
use crate::direct_match::concepts::vm_fused::schema::FusedBucket;
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_trie::schema::{
    ClauseSet, DIRECT_PLAN_ROOT_SLOT0, KindLut, LeafOverride, MAX_DAG_RESUME_NODES, SplitKey,
    TextTrie, TrieNode,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{DirectProgram, DirectProgramBody};
use ryo_language::Flag;
use ryo_relations::table::types::Count;
use std::iter;

/// Verify `id` is either [`TRIE_EMPTY`] or a valid index into `trie_arena`.
fn verify_trie_id(id: TrieId, arena_len: Count) -> Result<(), DirectCompileError> {
    if id == TRIE_EMPTY {
        return Ok(());
    }
    let Ok(idx) = usize::try_from(id.0) else {
        return Err(DirectCompileError::InvalidCapture);
    };
    if idx >= arena_len.0 {
        return Err(DirectCompileError::InvalidCapture);
    }
    Ok(())
}

/// Verify a [`LeafOverride`] index against `direct_plans` or `resume_specs`.
fn verify_leaf_override(
    leaf_override: LeafOverride,
    direct_plans_len: Count,
    resume_specs_len: Count,
) -> Result<(), DirectCompileError> {
    match leaf_override {
        LeafOverride::Direct(plan_id) => {
            if plan_id != DIRECT_PLAN_ROOT_SLOT0 && usize::from(plan_id) >= direct_plans_len.0 {
                return Err(DirectCompileError::InvalidCapture);
            }
            Ok(())
        }
        LeafOverride::Resume(spec_id) => {
            if usize::from(spec_id) >= resume_specs_len.0 {
                return Err(DirectCompileError::InvalidCapture);
            }
            Ok(())
        }
    }
}

/// Verify every set bit in `clauses` references a valid clause ordinal in `0..clause_count`.
fn verify_clause_set(clauses: &ClauseSet, clause_count: Count) -> Result<(), DirectCompileError> {
    for (word, mask) in
        iter::once((clauses.word0, clauses.mask0)).chain(clauses.extra.iter().copied())
    {
        if mask == 0 {
            continue;
        }
        let Ok(highest_bit) = usize::try_from(mask.ilog2()) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        let Some(base) = usize::from(word).checked_mul(64_usize) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        let Some(max_cid) = base.checked_add(highest_bit) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        if max_cid >= clause_count.0 {
            return Err(DirectCompileError::InvalidCapture);
        }
    }
    Ok(())
}

/// Verify a `TextTrie` holding live child `TrieId` dispatch targets and `branch_clauses`.
fn verify_dispatch_text_trie(
    trie: &TextTrie,
    arena_len: Count,
    clause_count: Count,
) -> Result<(), DirectCompileError> {
    match trie {
        TextTrie::Empty => Ok(()),
        TextTrie::One { id, .. } => {
            if *id != TRIE_EMPTY && !usize::try_from(id.0).is_ok_and(|idx| idx < arena_len.0) {
                return Err(DirectCompileError::InvalidCapture);
            }
            Ok(())
        }
        TextTrie::Small(data) => {
            for entry in &data.entries {
                if entry.id != TRIE_EMPTY
                    && !usize::try_from(entry.id.0).is_ok_and(|idx| idx < arena_len.0)
                {
                    return Err(DirectCompileError::InvalidCapture);
                }
            }
            Ok(())
        }
        TextTrie::Hash(data) => {
            for (word, mask) in iter::once((data.branch_clauses.word0, data.branch_clauses.mask0))
                .chain(data.branch_clauses.extra.iter().copied())
            {
                if mask == 0 {
                    continue;
                }
                let Ok(highest) = usize::try_from(mask.ilog2()) else {
                    return Err(DirectCompileError::InvalidCapture);
                };
                let Some(max_cid) = usize::from(word)
                    .checked_mul(64_usize)
                    .and_then(|base| base.checked_add(highest))
                else {
                    return Err(DirectCompileError::InvalidCapture);
                };
                if max_cid >= clause_count.0 {
                    return Err(DirectCompileError::InvalidCapture);
                }
            }
            for &id in data.map.values() {
                if id != TRIE_EMPTY && !usize::try_from(id.0).is_ok_and(|idx| idx < arena_len.0) {
                    return Err(DirectCompileError::InvalidCapture);
                }
            }
            Ok(())
        }
    }
}

/// Verify a `KindLut`'s child `TrieId`s, dense slot indices, and `branch_clauses`.
fn verify_kind_lut(
    lut: &KindLut,
    arena_len: Count,
    clause_count: Count,
) -> Result<(), DirectCompileError> {
    let check_id = |id: TrieId| -> Result<(), DirectCompileError> {
        if id != TRIE_EMPTY && !usize::try_from(id.0).is_ok_and(|idx| idx < arena_len.0) {
            return Err(DirectCompileError::InvalidCapture);
        }
        Ok(())
    };
    match lut {
        KindLut::Empty => Ok(()),
        KindLut::One(_, id) => check_id(*id),
        KindLut::Two(_, first, _, second) => {
            check_id(*first)?;
            check_id(*second)
        }
        KindLut::Table(tbl) => {
            for (word, mask) in iter::once((tbl.branch_clauses.word0, tbl.branch_clauses.mask0))
                .chain(tbl.branch_clauses.extra.iter().copied())
            {
                if mask == 0 {
                    continue;
                }
                let Ok(highest) = usize::try_from(mask.ilog2()) else {
                    return Err(DirectCompileError::InvalidCapture);
                };
                let Some(max_cid) = usize::from(word)
                    .checked_mul(64_usize)
                    .and_then(|base| base.checked_add(highest))
                else {
                    return Err(DirectCompileError::InvalidCapture);
                };
                if max_cid >= clause_count.0 {
                    return Err(DirectCompileError::InvalidCapture);
                }
            }
            for &id in &tbl.slots {
                check_id(id)?;
            }
            for &slot in &tbl.kind_to_slot {
                if slot != u16::MAX && usize::from(slot) >= tbl.slots.len() {
                    return Err(DirectCompileError::InvalidCapture);
                }
            }
            Ok(())
        }
    }
}

/// Verify every `DecisionDag` root table, resume spec table, and flat leaf override table.
fn verify_dag_tables(body: &DirectProgramBody) -> Result<(), DirectCompileError> {
    let clause_count = body.clauses.len();
    let arena_len = Count(body.trie_arena.len());
    let direct_plans_len = Count(body.direct_plans.len());
    let resume_specs_len = Count(body.resume_specs.len());
    for &root in body.kind_tries.iter().chain(body.exclude_kind_tries.iter()) {
        verify_trie_id(root, arena_len)?;
    }
    for spec in &body.resume_specs {
        if spec.trail_indices.len() > MAX_DAG_RESUME_NODES {
            return Err(DirectCompileError::VmCapacityExceeded);
        }
    }
    for (trail_len, reg_bind) in body.resume_specs.iter().flat_map(|spec| {
        spec.regs
            .iter()
            .map(|bind| (spec.trail_indices.len(), bind))
    }) {
        if usize::from(reg_bind.reg) >= MAX_VM_REGS || usize::from(reg_bind.node_idx) >= trail_len {
            return Err(DirectCompileError::InvalidCapture);
        }
    }
    for (trail_len, slot_bind) in body.resume_specs.iter().flat_map(|spec| {
        spec.slots
            .iter()
            .map(|bind| (spec.trail_indices.len(), bind))
    }) {
        if usize::from(slot_bind.node_idx) >= trail_len {
            return Err(DirectCompileError::InvalidCapture);
        }
    }
    for (trail_len, &anc_node) in body.resume_specs.iter().flat_map(|spec| {
        spec.extra_anc_nodes
            .iter()
            .map(|node| (spec.trail_indices.len(), node))
    }) {
        if usize::from(anc_node) >= trail_len {
            return Err(DirectCompileError::InvalidCapture);
        }
    }
    for &(raw_cid, leaf_override) in &body.leaf_overrides {
        if usize::from(raw_cid) >= clause_count {
            return Err(DirectCompileError::InvalidCapture);
        }
        verify_leaf_override(leaf_override, direct_plans_len, resume_specs_len)?;
    }
    Ok(())
}

/// Verify one leaf `TrieNode` (`SingleLeaf`, `DirectLeaf`, `ResumeLeaf`, or `Leaf`).
fn verify_trie_leaf(node: &TrieNode, body: &DirectProgramBody) -> Result<(), DirectCompileError> {
    let clause_count = Count(body.clauses.len());
    let direct_plans_len = Count(body.direct_plans.len());
    let resume_specs_len = Count(body.resume_specs.len());
    let check_single = |cid: ClauseU16,
                        word: PackedWordIdx,
                        bit: PackedWordMask|
     -> Result<(), DirectCompileError> {
        if usize::from(cid.0) >= clause_count.0
            || word.0 != (cid.0 >> 6_u16)
            || bit.0 != (1_u64 << (cid.0 & 63_u16))
        {
            return Err(DirectCompileError::InvalidCapture);
        }
        Ok(())
    };
    match node {
        TrieNode::SingleLeaf { cid, word, bit, .. } => {
            check_single(ClauseU16(*cid), PackedWordIdx(*word), PackedWordMask(*bit))
        }
        TrieNode::DirectLeaf(data) => {
            check_single(
                ClauseU16(data.cid),
                PackedWordIdx(data.word),
                PackedWordMask(data.bit),
            )?;
            verify_leaf_override(
                LeafOverride::Direct(data.plan_id),
                direct_plans_len,
                resume_specs_len,
            )
        }
        TrieNode::ResumeLeaf(data) => {
            check_single(
                ClauseU16(data.cid),
                PackedWordIdx(data.word),
                PackedWordMask(data.bit),
            )?;
            verify_leaf_override(
                LeafOverride::Resume(data.spec_id),
                direct_plans_len,
                resume_specs_len,
            )
        }
        TrieNode::Leaf(multi) => {
            verify_clause_set(&multi.clauses, clause_count)?;
            let Ok(lo) = usize::try_from(multi.overrides_start) else {
                return Err(DirectCompileError::InvalidCapture);
            };
            let Some(hi) = lo.checked_add(usize::from(multi.overrides_len)) else {
                return Err(DirectCompileError::InvalidCapture);
            };
            let Some(entries) = body.leaf_overrides.get(lo..hi) else {
                return Err(DirectCompileError::InvalidCapture);
            };
            let mut prev_cid = ClauseU16(0);
            let mut has_prev = Flag::Lowered;
            for &(raw_cid, leaf_override) in entries {
                let cid = ClauseU16(raw_cid);
                if has_prev == Flag::Raised && cid.0 <= prev_cid.0 {
                    return Err(DirectCompileError::InvalidCapture);
                }
                if dag_emit_vm_tables::clause_set_contains(&multi.clauses, cid) == Flag::Lowered {
                    return Err(DirectCompileError::InvalidCapture);
                }
                verify_leaf_override(leaf_override, direct_plans_len, resume_specs_len)?;
                prev_cid = cid;
                has_prev = Flag::Raised;
            }
            Ok(())
        }
        TrieNode::Split { .. }
        | TrieNode::Field { .. }
        | TrieNode::ChildKind { .. }
        | TrieNode::ChildFactScan(_)
        | TrieNode::Parent { .. }
        | TrieNode::ResetToRoot { .. } => Ok(()),
    }
}

/// Verify one `SplitKey`'s child `TrieId`s, lookup tables, and `branch_clauses`.
fn verify_split_key(
    key: &SplitKey,
    arena_len: Count,
    clause_count: Count,
) -> Result<(), DirectCompileError> {
    match key {
        SplitKey::Tag(lut) | SplitKey::ParentKind(lut) => {
            verify_kind_lut(lut, arena_len, clause_count)
        }
        SplitKey::Text(trie)
        | SplitKey::StaticName(trie)
        | SplitKey::QualifiedName(trie)
        | SplitKey::BindingKind(trie)
        | SplitKey::BindingTargetText(trie)
        | SplitKey::BindingTarget(trie)
        | SplitKey::Op(trie) => verify_dispatch_text_trie(trie, arena_len, clause_count),
        SplitKey::BindingState(arr) => {
            for &id in arr.as_ref() {
                verify_trie_id(id, arena_len)?;
            }
            Ok(())
        }
        SplitKey::BindingAccess(arr) => {
            for &id in arr.as_ref() {
                verify_trie_id(id, arena_len)?;
            }
            Ok(())
        }
        SplitKey::FirstByte(fb) => {
            verify_clause_set(&fb.branch_clauses, clause_count)?;
            verify_trie_id(fb.non_ascii, arena_len)?;
            for &id in &fb.buckets {
                verify_trie_id(id, arena_len)?;
            }
            for &idx in &fb.lut {
                if idx != u8::MAX && usize::from(idx) >= fb.buckets.len() {
                    return Err(DirectCompileError::InvalidCapture);
                }
            }
            Ok(())
        }
        SplitKey::HasByte { next, .. }
        | SplitKey::FactZero { next, .. }
        | SplitKey::FactCmpSpan { next, .. }
        | SplitKey::HasSemanticEdge { next, .. } => verify_trie_id(*next, arena_len),
        SplitKey::NotInText { excluded, next }
        | SplitKey::NotInStaticName { excluded, next }
        | SplitKey::NotInStringDecoded { excluded, next } => {
            if let TextTrie::Hash(data) = excluded {
                verify_clause_set(&data.branch_clauses, clause_count)?;
            }
            verify_trie_id(*next, arena_len)
        }
        SplitKey::FactRegex(data) => verify_trie_id(data.next, arena_len),
        SplitKey::TextRegex(data) => verify_trie_id(data.next, arena_len),
        SplitKey::ScopedGuards(data) => verify_trie_id(data.next, arena_len),
    }
}

/// Verify one non-leaf, non-`Split` branch `TrieNode` (`Field`, `ChildKind`, `ChildFactScan`, `Parent`, `ResetToRoot`).
fn verify_trie_branch(node: &TrieNode, body: &DirectProgramBody) -> Result<(), DirectCompileError> {
    let clause_count = Count(body.clauses.len());
    let arena_len = Count(body.trie_arena.len());
    match node {
        TrieNode::Field {
            by_kind,
            any_kind,
            absent,
            multi_only,
            wildcard,
            ..
        } => {
            verify_kind_lut(by_kind, arena_len, clause_count)?;
            verify_trie_id(*any_kind, arena_len)?;
            verify_trie_id(*absent, arena_len)?;
            verify_trie_id(*multi_only, arena_len)?;
            verify_trie_id(*wildcard, arena_len)
        }
        TrieNode::ChildKind { by_kind, wildcard }
        | TrieNode::Parent {
            by_kind, wildcard, ..
        } => {
            verify_kind_lut(by_kind, arena_len, clause_count)?;
            verify_trie_id(*wildcard, arena_len)
        }
        TrieNode::ChildFactScan(scan) => {
            verify_trie_id(scan.next, arena_len)?;
            verify_trie_id(scan.wildcard, arena_len)
        }
        TrieNode::ResetToRoot { next } => verify_trie_id(*next, arena_len),
        TrieNode::SingleLeaf { .. }
        | TrieNode::DirectLeaf(_)
        | TrieNode::ResumeLeaf(_)
        | TrieNode::Leaf(_)
        | TrieNode::Split { .. } => Ok(()),
    }
}

/// Verify every `ClauseId` and internal trie reference inside a [`FusedBucket`].
fn verify_fused_bucket(
    bucket: &FusedBucket,
    body: &DirectProgramBody,
    domain: DispatchBucketDomain,
) -> Result<(), DirectCompileError> {
    let check_cid = |cid: ClauseId| -> Result<(), DirectCompileError> {
        let Some(clause) = body.clauses.get(cid.0) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        if body.fast_gates.get(cid.0).is_none() {
            return Err(DirectCompileError::InvalidCapture);
        }
        match domain {
            DispatchBucketDomain::NodeToken => match &clause.token_root {
                TokenRootPresence::Token(meta) if meta.flat_scope == Flag::Lowered => Ok(()),
                TokenRootPresence::Token(_) | TokenRootPresence::NodeOnly => {
                    Err(DirectCompileError::InvalidCapture)
                }
            },
            DispatchBucketDomain::FlatToken => match &clause.token_root {
                TokenRootPresence::Token(meta) if meta.flat_scope == Flag::Raised => Ok(()),
                TokenRootPresence::Token(_) | TokenRootPresence::NodeOnly => {
                    Err(DirectCompileError::InvalidCapture)
                }
            },
            DispatchBucketDomain::Line => Ok(()),
        }
    };
    for cid in bucket
        .exact
        .map
        .values()
        .flat_map(|slice| slice.iter().copied())
        .chain(bucket.exact.unique_clauses.iter().copied())
        .chain(
            bucket
                .exact_line
                .map
                .values()
                .flat_map(|slice| slice.iter().copied()),
        )
        .chain(bucket.exact_line.unique_clauses.iter().copied())
        .chain(
            bucket
                .owner_kind
                .map
                .values()
                .flat_map(|slice| slice.iter().copied()),
        )
        .chain(bucket.owner_kind.unique_clauses.iter().copied())
        .chain(bucket.kind_only.iter().copied())
        .chain(
            bucket
                .regex_chunks
                .iter()
                .flat_map(|chunk| chunk.clauses.iter().copied()),
        )
        .chain(bucket.min_len.entries.iter().map(|&(_, cid)| cid))
        .chain(
            bucket
                .exclude_prefixes
                .entries
                .iter()
                .map(|entry| entry.clause),
        )
    {
        check_cid(cid)?;
    }
    for chunk in &bucket.regex_chunks {
        if chunk.clauses.len() > 1 && chunk.patterns.len() != chunk.clauses.len() {
            return Err(DirectCompileError::InvalidCapture);
        }
    }
    let prefix_nodes_len = bucket.exclude_prefixes.nodes.len();
    for edge in bucket
        .exclude_prefixes
        .nodes
        .iter()
        .flat_map(|node| node.edges.iter())
    {
        let Ok(target) = usize::try_from(edge.target.0) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        if target >= prefix_nodes_len {
            return Err(DirectCompileError::InvalidCapture);
        }
    }
    Ok(())
}

/// Verify all fused token-root and line-root dispatch buckets in `body`.
fn verify_fused_dispatch(body: &DirectProgramBody) -> Result<(), DirectCompileError> {
    for bucket in &body.node_token_dispatch {
        verify_fused_bucket(bucket, body, DispatchBucketDomain::NodeToken)?;
    }
    verify_fused_bucket(
        &body.node_any_token_dispatch,
        body,
        DispatchBucketDomain::NodeToken,
    )?;
    for bucket in &body.flat_token_dispatch {
        verify_fused_bucket(bucket, body, DispatchBucketDomain::FlatToken)?;
    }
    verify_fused_bucket(
        &body.flat_any_token_dispatch,
        body,
        DispatchBucketDomain::FlatToken,
    )?;
    verify_fused_bucket(&body.line_dispatch, body, DispatchBucketDomain::Line)?;
    verify_fused_bucket(&body.line_prev_dispatch, body, DispatchBucketDomain::Line)?;
    verify_fused_bucket(&body.line_next_dispatch, body, DispatchBucketDomain::Line)
}

/// Verify token-root, file, exclude, binding-root, file-guard, and spatial-set references.
fn verify_clause_tables(body: &DirectProgramBody) -> Result<(), DirectCompileError> {
    let clause_count = body.clauses.len();
    for &cid in &body.token_root_clauses {
        let Some(clause) = body.clauses.get(cid.0) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        if !matches!(clause.token_root, TokenRootPresence::Token(_)) {
            return Err(DirectCompileError::InvalidCapture);
        }
    }
    for cid in body
        .file_clauses
        .iter()
        .copied()
        .chain(
            body.rule_exclude_clauses
                .iter()
                .flat_map(|slice| slice.iter().copied()),
        )
        .chain(body.binding_root_clauses.iter().map(|br| br.cid))
        .chain(body.file_guard_groups.iter().flat_map(|group| {
            iter::once(group.representative).chain(group.members.iter().copied())
        }))
    {
        if cid.0 >= clause_count {
            return Err(DirectCompileError::InvalidCapture);
        }
    }
    let spatial_len = body.spatial_sets.len();
    for clause in &body.clauses {
        match clause.spatial_ref {
            ClauseSpatialRef::None => {}
            ClauseSpatialRef::Outside(id) | ClauseSpatialRef::Inside(id) => {
                if usize::from(id.0) >= spatial_len {
                    return Err(DirectCompileError::InvalidCapture);
                }
            }
        }
    }
    Ok(())
}

/// Verify compact slice bounds and clause ordinals inside `body.base_admit`.
fn verify_base_admit(body: &DirectProgramBody) -> Result<(), DirectCompileError> {
    let clause_count = body.clauses.len();
    let admit = &body.base_admit;
    for meta in admit
        .emit_screened_meta
        .iter()
        .chain(admit.exclude_screened_meta.iter())
    {
        if usize::from(meta.cid) >= clause_count
            || usize::from(meta.descend_idx) >= admit.descend_pool.len()
        {
            return Err(DirectCompileError::InvalidCapture);
        }
    }
    for item in &admit.flat_lit_clauses {
        let Ok(lo) = usize::try_from(item.group_start) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        let Some(hi) = lo.checked_add(usize::from(item.group_len)) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        if usize::from(item.cid) >= clause_count || hi > admit.flat_lit_groups.len() {
            return Err(DirectCompileError::InvalidCapture);
        }
    }
    for item in &admit.flat_regex_clauses {
        let Ok(lo) = usize::try_from(item.id_start) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        let Some(hi) = lo.checked_add(usize::from(item.id_len)) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        if usize::from(item.cid) >= clause_count || hi > admit.flat_regex_ids.len() {
            return Err(DirectCompileError::InvalidCapture);
        }
    }
    for scr in &admit.node_tree_screens {
        if usize::from(scr.cid) >= clause_count {
            return Err(DirectCompileError::InvalidCapture);
        }
    }
    for scr in &admit.token_tree_screens {
        if usize::from(scr.cid) >= clause_count {
            return Err(DirectCompileError::InvalidCapture);
        }
    }
    for delta in admit
        .screened_deltas
        .iter()
        .chain(admit.exclude_deltas.iter())
    {
        let Ok(t_lo) = usize::try_from(delta.trie_start) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        let Ok(t_len) = usize::try_from(delta.trie_len) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        let Some(t_hi) = t_lo.checked_add(t_len) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        let Ok(k_lo) = usize::try_from(delta.kind_start) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        let Some(k_hi) = k_lo.checked_add(usize::from(delta.kind_len)) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        if delta.clause.0 >= clause_count
            || t_hi > admit.delta_trie_words.len()
            || k_hi > admit.delta_kinds.len()
        {
            return Err(DirectCompileError::InvalidCapture);
        }
    }
    Ok(())
}

/// Exhaustively verify every compiled invariant of `program` in one canonical post-compile pass.
pub(super) fn verify_direct_program(program: &DirectProgram) -> Result<(), DirectCompileError> {
    let body = program.body.as_ref();
    let clause_count = Count(body.clauses.len());
    if body.fast_gates.len() != clause_count.0 {
        return Err(DirectCompileError::InvalidCapture);
    }
    verify_dag_tables(body)?;
    let arena_len = Count(body.trie_arena.len());
    for node in &body.trie_arena {
        match node {
            TrieNode::SingleLeaf { .. }
            | TrieNode::DirectLeaf(_)
            | TrieNode::ResumeLeaf(_)
            | TrieNode::Leaf(_) => verify_trie_leaf(node, body)?,
            TrieNode::Split { key, wildcard } => {
                verify_trie_id(*wildcard, arena_len)?;
                verify_split_key(key, arena_len, clause_count)?;
            }
            TrieNode::Field { .. }
            | TrieNode::ChildKind { .. }
            | TrieNode::ChildFactScan(_)
            | TrieNode::Parent { .. }
            | TrieNode::ResetToRoot { .. } => verify_trie_branch(node, body)?,
        }
    }
    verify_fused_dispatch(body)?;
    verify_clause_tables(body)?;
    verify_base_admit(body)?;
    Ok(())
}

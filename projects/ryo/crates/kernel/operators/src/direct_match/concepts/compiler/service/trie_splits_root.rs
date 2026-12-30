//! Root-level `DispatchTrie` split planners (`Tag`, `ParentKind`, `ResetToRoot`), seeding, and node assembly.

use super::super::types::{DraftClause, TrieBuildState};
use super::super::types::{KindLutPairs, TextTrieEntries};
use super::ir_builders;
use super::{trie_select, trie_splits_drain, trie_splits_field};
use crate::direct_match::concepts::compiler_dag_ir::constants::{MAX_SHAPE_ATOMS, NO_IR_NODE};
use crate::direct_match::concepts::compiler_dag_ir::schema::{ClauseIr, DagAtom};
use crate::direct_match::concepts::compiler_dag_ir::types::{
    AtomBitMask, FieldNodeMask, IrNodeIdx,
};
use crate::direct_match::concepts::compiler_shape::types::{ClauseU16, CompilerByte, KindCodeKey};
use crate::direct_match::concepts::compiler_trie::constants::{
    MAX_ROOT_USED_FIELDS, NO_FIELD_BIND, NO_USED_FIELD, USED_FIRST_BYTE, USED_NOT_IN_STATIC_NAME,
    USED_NOT_IN_STRING_DECODED, USED_NOT_IN_TEXT, USED_OP, USED_PARENT, USED_TAG, USED_TEXT,
};
use crate::direct_match::concepts::compiler_trie::schema::{
    ActiveShapeIr, BinarySplitOp, BuildStep, Entry, KindEntry, KindLutSplitPlan, PendingAnyKind,
    PendingFieldSplit, PendingSplit, SplitBranch, SplitPlan, TextBranchTarget, TriePackInputs,
    TrieWorklist,
};
use crate::direct_match::concepts::compiler_trie::types::{
    AtomBitLookup, AtomQuery, EntrySpan, FieldPick, KindLutOp, NotInSplitKind, OwnedBuildCtx,
    ParentKindPick, ParentKinds, PendingKindSlot, ResultSlot, SmallListLen, SplitKind, TagPick,
    TrailSlot, TrieAscent, TrieDepth, TrieMask, UsedByteList,
};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_trie::schema::{
    ChildFactScanData, ClauseSet, FactRegexSplit, FirstByteSplit, KindLut, ScopedGuardsSplit,
    SplitKey, TextRegexSplit, TrieNode,
};
use crate::direct_match::errors::DirectCompileError;
use ryo_language::{Count, FieldCode, Flag};
use ryo_relations::description::types::BindingTargetSource;

/// Build the initial root-level `OwnedBuildCtx` from pack-wide capabilities and grammar bounds.
pub(super) const fn root_build_ctx(inputs: &TriePackInputs<'_>) -> OwnedBuildCtx {
    OwnedBuildCtx {
        depth: TrieDepth(0),
        trail_len: TrailSlot(1),
        used_mask: TrieMask(0),
        root_used_mask: TrieMask(0),
        used_fields_head: NO_USED_FIELD,
        root_used_fields_head: NO_USED_FIELD,
        root_used_fields_len: SmallListLen(0),
        used_bytes: UsedByteList {
            items: [CompilerByte(0), CompilerByte(0), CompilerByte(0)],
            len: SmallListLen(0),
        },
        max_kind: inputs.max_kind,
        node_kinds: inputs.node_kinds,
        multi_valued_fields: inputs.multi_valued_fields,
        binding_target_source: inputs.binding_target_source,
        in_multi_field: Flag::Lowered,
        after_child_kind: Flag::Lowered,
        ascent: TrieAscent::AtOrBelowRoot,
    }
}

/// Append initial root-level trie entries for a single kind bucket `ids` directly into `out`.
pub(super) fn append_bucket_entries<'a>(
    out: &mut Vec<Entry<'a>>,
    ids: &[ClauseId],
    drafts: &'a [DraftClause],
    clause_irs: &'a [ClauseIr],
) -> Result<Count, DirectCompileError> {
    let start = out.len();
    out.reserve(ids.len());
    for id in ids {
        let (Some(draft), Some(ir)) = (drafts.get(id.0), clause_irs.get(id.0)) else {
            continue;
        };
        let cid = match u16::try_from(id.0) {
            Ok(val) if val < u16::MAX => ClauseU16(val),
            Ok(_) | Err(_) => return Err(DirectCompileError::InvalidCapture),
        };
        let (node_idx, atoms_rem, raw_shape) = match ir {
            ClauseIr::Node(node_ir) => {
                let Some(root_ir) = node_ir.nodes.first() else {
                    return Err(DirectCompileError::InvalidCapture);
                };
                (IrNodeIdx(0), root_ir.all_atoms_mask, &root_ir.vm_shape)
            }
            ClauseIr::Passthrough { .. } => (NO_IR_NODE, AtomBitMask(0), &draft.root),
        };
        out.push(Entry {
            cid,
            ir,
            raw_shape,
            node_idx,
            atoms_rem,
            root_atoms_rem: atoms_rem,
            consumed_fields: FieldNodeMask(0),
            field_bind_head: NO_FIELD_BIND,
            text_or_op: Flag::Lowered,
            root_fact_cmp_span: draft.root_fact_cmp_span,
        });
    }
    Ok(Count(out.len() - start))
}

/// Seed `work` with all emit and exclude root kind buckets in deterministic LIFO pop order.
pub(super) fn seed_root_worklist<'a>(
    work: &mut TrieWorklist<'a>,
    drafts: &'a [DraftClause],
    clause_irs: &'a [ClauseIr],
    inputs: &TriePackInputs<'_>,
) -> Result<(), DirectCompileError> {
    let root_ctx = root_build_ctx(inputs);
    let emit_len = inputs.emit_by_kind.len();
    for (idx, bucket) in inputs.exclude_by_kind.iter().enumerate().rev() {
        let start = work.entry_buf.len();
        let len = append_bucket_entries(&mut work.entry_buf, bucket, drafts, clause_irs)?;
        if len.0 != 0 {
            work.steps.push(BuildStep::Expand {
                entries: EntrySpan {
                    start: Count(start),
                    len,
                },
                ctx: root_ctx,
                dest: ResultSlot(emit_len + idx),
            });
        }
    }
    for (idx, bucket) in inputs.emit_by_kind.iter().enumerate().rev() {
        let start = work.entry_buf.len();
        let len = append_bucket_entries(&mut work.entry_buf, bucket, drafts, clause_irs)?;
        if len.0 != 0 {
            work.steps.push(BuildStep::Expand {
                entries: EntrySpan {
                    start: Count(start),
                    len,
                },
                ctx: root_ctx,
                dest: ResultSlot(idx),
            });
        }
    }
    Ok(())
}

/// Inspect `entry` for a single exact tag constraint.
fn extract_entry_tag(entry: &Entry<'_>) -> TagPick {
    match trie_splits_drain::active_shape_ir(entry) {
        ActiveShapeIr::Ir(shape_ir) => {
            let AtomBitLookup::Bit(bit) =
                trie_splits_drain::find_atom_bit(shape_ir, entry.atoms_rem, AtomQuery::Tag)
            else {
                return TagPick::Absent;
            };
            match shape_ir.atoms.get(usize::from(bit.0)) {
                Some(DagAtom::Tag(tag)) => TagPick::Atom { bit, tag: *tag },
                _ => TagPick::Absent,
            }
        }
        ActiveShapeIr::Raw(shape) => match shape.tags.as_ref() {
            [only_tag] => TagPick::Raw(*only_tag),
            _ => TagPick::Absent,
        },
    }
}

/// Plans a tag lookup split when any entry requires a single exact tag.
pub(super) fn plan_tag_split<'a>(entries: &[Entry<'a>], ctx: OwnedBuildCtx) -> SplitPlan<'a> {
    if (ctx.used_mask.0 & USED_TAG.0) != 0
        || !entries
            .iter()
            .any(|entry| !matches!(extract_entry_tag(entry), TagPick::Absent))
    {
        return SplitPlan::Leaf;
    }
    let mut raw = Vec::with_capacity(entries.len());
    let mut wildcard = Vec::with_capacity(entries.len());
    for &entry in entries {
        match extract_entry_tag(&entry) {
            TagPick::Atom { bit, tag } => {
                raw.push(KindEntry {
                    key: KindCodeKey(u16::from(tag)),
                    entry: trie_splits_drain::consume_atom(entry, bit),
                });
            }
            TagPick::Raw(tag) => {
                raw.push(KindEntry {
                    key: KindCodeKey(u16::from(tag)),
                    entry,
                });
            }
            TagPick::Absent => wildcard.push(entry),
        }
    }
    if raw.is_empty() {
        return SplitPlan::Leaf;
    }
    let mut buckets = trie_splits_drain::build_kind_buckets_plan(raw);
    wildcard.append(&mut buckets.overflow);
    let next_mask = TrieMask(ctx.used_mask.0 | USED_TAG.0);
    let next_ctx = OwnedBuildCtx {
        used_mask: next_mask,
        root_used_mask: if ctx.depth.0 == 0 {
            next_mask
        } else {
            ctx.root_used_mask
        },
        ..ctx
    };
    SplitPlan::Branch(Box::new(SplitBranch::KindLut(Box::new(KindLutSplitPlan {
        op: KindLutOp::Tag,
        live: trie_select::live_set(entries),
        buckets,
        branch_ctx: next_ctx,
        wildcard,
        wild_ctx: next_ctx,
    }))))
}

/// Inspect `entry` for a narrow immediate-parent kind constraint.
fn extract_entry_parent_kinds<'a>(entry: &Entry<'a>, max_kind: Count) -> ParentKindPick<'a> {
    match trie_splits_drain::active_shape_ir(entry) {
        ActiveShapeIr::Ir(shape_ir) => {
            if let AtomBitLookup::Bit(bit) = trie_splits_drain::find_atom_bit(
                shape_ir,
                entry.atoms_rem,
                AtomQuery::ParentKindOnly,
            ) && let Some(DagAtom::ParentKindOnly(kinds)) =
                shape_ir.atoms.get(usize::from(bit.0))
            {
                return ParentKindPick::Atom {
                    bit,
                    kinds: kinds.as_ref(),
                };
            }
            if shape_ir.hints.parent_hint_kinds.is_empty() {
                ParentKindPick::Absent
            } else {
                ParentKindPick::Hint(shape_ir.hints.parent_hint_kinds.as_ref())
            }
        }
        ActiveShapeIr::Raw(shape) => match trie_select::direct_parent_kinds(shape, max_kind) {
            ParentKinds::Edge { kinds, .. } => ParentKindPick::Hint(kinds),
            ParentKinds::Absent => ParentKindPick::Absent,
        },
    }
}

/// Restores any `ParentKindOnly` atom bit on an overflow entry so `drain` consumes it.
fn restore_parent_kind_atom(entry: Entry<'_>) -> Entry<'_> {
    let ClauseIr::Node(ir) = entry.ir else {
        return entry;
    };
    let Some(root_ir) = ir.nodes.first() else {
        return entry;
    };
    let mut restored = entry;
    for (bit, atom) in root_ir.atoms.iter().enumerate() {
        if matches!(atom, DagAtom::ParentKindOnly(_)) && bit < MAX_SHAPE_ATOMS {
            let mask = 1_u64 << bit;
            restored.atoms_rem = AtomBitMask(restored.atoms_rem.0 | mask);
            restored.root_atoms_rem = AtomBitMask(restored.root_atoms_rem.0 | mask);
        }
    }
    restored
}

/// Plans a direct parent-kind lookup split at root depth.
pub(super) fn plan_parent_kind_split<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
) -> SplitPlan<'a> {
    if ctx.depth.0 != 0
        || (ctx.used_mask.0 & USED_PARENT.0) != 0
        || !entries.iter().any(|entry| {
            !matches!(
                extract_entry_parent_kinds(entry, ctx.max_kind),
                ParentKindPick::Absent
            )
        })
    {
        return SplitPlan::Leaf;
    }
    let mut raw = Vec::with_capacity(entries.len());
    let mut wildcard = Vec::with_capacity(entries.len());
    for &entry in entries {
        match extract_entry_parent_kinds(&entry, ctx.max_kind) {
            ParentKindPick::Atom { bit, kinds } => {
                trie_splits_drain::push_kind_entries(
                    &mut raw,
                    kinds,
                    ctx.max_kind,
                    trie_splits_drain::consume_atom(entry, bit),
                );
            }
            ParentKindPick::Hint(kinds) => {
                trie_splits_drain::push_kind_entries(&mut raw, kinds, ctx.max_kind, entry);
            }
            ParentKindPick::Absent => wildcard.push(entry),
        }
    }
    if raw.is_empty() {
        return SplitPlan::Leaf;
    }
    let mut buckets = trie_splits_drain::build_kind_buckets_plan(raw);
    wildcard.extend(buckets.overflow.drain(..).map(restore_parent_kind_atom));
    let next_mask = TrieMask(ctx.used_mask.0 | USED_PARENT.0);
    let next_ctx = OwnedBuildCtx {
        used_mask: next_mask,
        root_used_mask: next_mask,
        ..ctx
    };
    SplitPlan::Branch(Box::new(SplitBranch::KindLut(Box::new(KindLutSplitPlan {
        op: KindLutOp::ParentKind,
        live: trie_select::live_set(entries),
        buckets,
        branch_ctx: next_ctx,
        wildcard,
        wild_ctx: next_ctx,
    }))))
}

/// Resets one entry back to its root shape view and saved root remaining-atom bitmask.
fn reset_entry_to_root(entry: Entry<'_>) -> Entry<'_> {
    let (node_idx, raw_shape) = match entry.ir {
        ClauseIr::Node(ir) => {
            let root_shape = match ir.nodes.first() {
                Some(root_ir) => &root_ir.vm_shape,
                None => entry.raw_shape,
            };
            (IrNodeIdx(0), root_shape)
        }
        ClauseIr::Passthrough { .. } => (NO_IR_NODE, entry.raw_shape),
    };
    Entry {
        raw_shape,
        node_idx,
        atoms_rem: entry.root_atoms_rem,
        ..entry
    }
}

/// Plans resetting traversal back to root to perform additional root splits or drain root atoms.
pub(super) fn plan_reset_to_root<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    root_used_fields: &[FieldCode],
) -> SplitPlan<'a> {
    if ctx.depth.0 == 0 || ctx.in_multi_field == Flag::Raised {
        return SplitPlan::Leaf;
    }
    let any_root_atoms = entries.iter().any(|entry| entry.root_atoms_rem.0 != 0);
    if !any_root_atoms && usize::from(ctx.root_used_fields_len.0) >= MAX_ROOT_USED_FIELDS {
        return SplitPlan::Leaf;
    }
    let reset_entries: Vec<Entry<'a>> = entries.iter().copied().map(reset_entry_to_root).collect();
    let reset_mask = TrieMask(
        ctx.root_used_mask.0
            | USED_TAG.0
            | USED_TEXT.0
            | USED_OP.0
            | USED_PARENT.0
            | USED_FIRST_BYTE.0
            | USED_NOT_IN_TEXT.0
            | USED_NOT_IN_STATIC_NAME.0
            | USED_NOT_IN_STRING_DECODED.0,
    );
    let has_field = usize::from(ctx.root_used_fields_len.0) < MAX_ROOT_USED_FIELDS
        && matches!(
            trie_splits_field::pick_best_field_for_entries(
                &reset_entries,
                root_used_fields,
                ctx.max_kind,
                ctx.node_kinds,
                TrieAscent::AtOrBelowRoot,
                &ctx.multi_valued_fields,
            ),
            FieldPick::Field(_)
        );
    let has_root_split = trie_select::has_remaining_root_split(
        &reset_entries,
        reset_mask,
        ctx.max_kind,
        &ctx.multi_valued_fields,
    ) == Flag::Raised;
    if !any_root_atoms && !has_field && !has_root_split {
        return SplitPlan::Leaf;
    }
    let next_ctx = OwnedBuildCtx {
        depth: TrieDepth(0),
        used_mask: reset_mask,
        root_used_mask: reset_mask,
        used_fields_head: ctx.root_used_fields_head,
        in_multi_field: Flag::Lowered,
        ascent: TrieAscent::AtOrBelowRoot,
        ..ctx
    };
    SplitPlan::Branch(Box::new(SplitBranch::ResetToRoot {
        live: trie_select::live_set(entries),
        reset_entries,
        next_ctx,
    }))
}

/// Read one resolved child `TrieId` from `results`.
fn read_result(results: &[TrieId], slot: ResultSlot) -> TrieId {
    match results.get(slot.0) {
        Some(&id) => id,
        None => TRIE_EMPTY,
    }
}

/// Assemble the typed `SplitKey` for a compiled text/fact split.
fn build_text_split_key(
    kind: SplitKind,
    binding_target_source: BindingTargetSource,
    targets: Vec<TextBranchTarget>,
    branch_clauses: ClauseSet,
) -> SplitKey {
    match kind {
        SplitKind::BindingState => trie_splits_drain::build_binding_state_key(targets),
        SplitKind::BindingAccess => trie_splits_drain::build_binding_access_key(targets),
        SplitKind::BindingTarget => {
            let pairs: Vec<(Box<[u8]>, TrieId)> =
                targets.into_iter().map(|t| (t.word.0, t.target)).collect();
            let trie = ir_builders::build_text_trie(TextTrieEntries(pairs), branch_clauses);
            match binding_target_source {
                BindingTargetSource::Verbatim => SplitKey::BindingTargetText(trie),
                BindingTargetSource::MayBeSynthetic => SplitKey::BindingTarget(trie),
            }
        }
        SplitKind::Text
        | SplitKind::Op
        | SplitKind::StaticName
        | SplitKind::QualifiedName
        | SplitKind::BindingKind => {
            let pairs: Vec<(Box<[u8]>, TrieId)> =
                targets.into_iter().map(|t| (t.word.0, t.target)).collect();
            let trie = ir_builders::build_text_trie(TextTrieEntries(pairs), branch_clauses);
            match kind {
                SplitKind::Text | SplitKind::BindingState | SplitKind::BindingAccess => {
                    SplitKey::Text(trie)
                }
                SplitKind::Op => SplitKey::Op(trie),
                SplitKind::StaticName => SplitKey::StaticName(trie),
                SplitKind::QualifiedName => SplitKey::QualifiedName(trie),
                SplitKind::BindingKind => SplitKey::BindingKind(trie),
                SplitKind::BindingTarget => SplitKey::BindingTarget(trie),
            }
        }
    }
}

/// Assemble a binary split node from `op` and resolved child IDs.
fn assemble_binary_node(
    op: BinarySplitOp<'_>,
    binding_target_source: BindingTargetSource,
    next: TrieId,
    wildcard: TrieId,
) -> TrieNode {
    match op {
        BinarySplitOp::NotIn { kind, excluded } => {
            let key = match kind {
                NotInSplitKind::Text => SplitKey::NotInText { excluded, next },
                NotInSplitKind::StaticName => SplitKey::NotInStaticName { excluded, next },
                NotInSplitKind::StringDecoded => SplitKey::NotInStringDecoded { excluded, next },
            };
            TrieNode::Split { key, wildcard }
        }
        BinarySplitOp::ScopedGuards(guards) => TrieNode::Split {
            key: SplitKey::ScopedGuards(Box::new(ScopedGuardsSplit {
                req: guards.req,
                forbid: guards.forbid,
                next,
            })),
            wildcard,
        },
        BinarySplitOp::FactZero(property) => TrieNode::Split {
            key: SplitKey::FactZero { property, next },
            wildcard,
        },
        BinarySplitOp::HasSemanticEdge(edge) => TrieNode::Split {
            key: SplitKey::HasSemanticEdge { edge, next },
            wildcard,
        },
        BinarySplitOp::FactCmpSpan(key) => TrieNode::Split {
            key: SplitKey::FactCmpSpan {
                property: key.property,
                op: key.op,
                bound: key.bound,
                next,
            },
            wildcard,
        },
        BinarySplitOp::HasByte(byte) => TrieNode::Split {
            key: SplitKey::HasByte { byte: byte.0, next },
            wildcard,
        },
        BinarySplitOp::FactRegex {
            property,
            regex,
            expect_match,
        } => TrieNode::Split {
            key: SplitKey::FactRegex(Box::new(FactRegexSplit {
                property,
                regex,
                expect_match,
                next,
            })),
            wildcard,
        },
        BinarySplitOp::TextRegex {
            regex,
            expect_match,
        } => TrieNode::Split {
            key: SplitKey::TextRegex(Box::new(TextRegexSplit {
                regex,
                expect_match,
                next,
            })),
            wildcard,
        },
        BinarySplitOp::ChildFactScan {
            kinds,
            fact,
            expect_exists,
        } => TrieNode::ChildFactScan(Box::new(ChildFactScanData {
            kinds,
            fact,
            expect_exists,
            next,
            wildcard,
        })),
        BinarySplitOp::DrainAtom { atom, matched_cids } => trie_splits_drain::build_node_for_atom(
            atom,
            binding_target_source,
            next,
            wildcard,
            matched_cids,
        ),
    }
}

/// Assemble a `KindLut`-backed node (`Tag`, `ParentKind`, `Parent`, `ChildKind`).
pub(super) fn assemble_kind_lut_node(
    state: &mut TrieBuildState,
    op: KindLutOp,
    live: ClauseSet,
    slots: Vec<PendingKindSlot>,
    branch_clauses: ClauseSet,
    wild_slot: ResultSlot,
    results: &[TrieId],
) -> TrieId {
    let pairs: Vec<(u16, TrieId)> = slots
        .into_iter()
        .map(|item| (item.key.0, read_result(results, item.slot)))
        .collect();
    let lut = ir_builders::build_kind_lut(KindLutPairs(pairs), branch_clauses);
    let wildcard = read_result(results, wild_slot);
    if matches!(lut, KindLut::Empty) {
        return wildcard;
    }
    let node = match op {
        KindLutOp::Tag => TrieNode::Split {
            key: SplitKey::Tag(lut),
            wildcard,
        },
        KindLutOp::ParentKind => TrieNode::Split {
            key: SplitKey::ParentKind(lut),
            wildcard,
        },
        KindLutOp::ParentAscend(steps) => TrieNode::Parent {
            steps: steps.0,
            by_kind: lut,
            wildcard,
        },
        KindLutOp::ChildKind => TrieNode::ChildKind {
            by_kind: lut,
            wildcard,
        },
    };
    state.alloc(node, live)
}

/// Finalize a pre-reserved `TrieNode::Field` placeholder node.
pub(super) fn assemble_field_node(
    state: &mut TrieBuildState,
    pending: PendingFieldSplit,
    results: &[TrieId],
) -> TrieId {
    let mut pairs = Vec::with_capacity(pending.direct_slots.len() + pending.through_slots.len());
    for item in pending.direct_slots {
        pairs.push((item.key.0, read_result(results, item.slot)));
    }
    for item in pending.through_slots {
        let next = read_result(results, item.slot);
        if next != TRIE_EMPTY {
            let wrapped = state.alloc(TrieNode::ResetToRoot { next }, item.live);
            pairs.push((item.key.0, wrapped));
        }
    }
    let by_kind = ir_builders::build_kind_lut(KindLutPairs(pairs), pending.branch_clauses);
    let resolved_any = match pending.any_kind {
        PendingAnyKind::Direct(slot) => read_result(results, slot),
        PendingAnyKind::ThroughReset { slot, live } => {
            let next = read_result(results, slot);
            if next == TRIE_EMPTY {
                TRIE_EMPTY
            } else {
                state.alloc(TrieNode::ResetToRoot { next }, live)
            }
        }
    };
    let absent = read_result(results, pending.absent_slot);
    let multi_only = read_result(results, pending.multi_slot);
    let wild_id = read_result(results, pending.wild_slot);
    if !matches!(by_kind, KindLut::Empty)
        || resolved_any != TRIE_EMPTY
        || absent != TRIE_EMPTY
        || multi_only != TRIE_EMPTY
    {
        state.set_node(
            pending.field_node_id,
            TrieNode::Field {
                field: pending.field,
                by_kind,
                any_kind: resolved_any,
                absent,
                multi_only,
                wildcard: wild_id,
                stream_children: Flag::Lowered,
            },
        );
        pending.field_node_id
    } else {
        state.set_node(
            pending.field_node_id,
            TrieNode::ResetToRoot { next: wild_id },
        );
        wild_id
    }
}

/// Assemble and allocate (or finalize) a [`PendingSplit`] once all child slots are resolved.
pub(super) fn assemble_split_node(
    state: &mut TrieBuildState,
    pending: PendingSplit<'_>,
    results: &[TrieId],
) -> TrieId {
    match pending {
        PendingSplit::KindLut {
            op,
            live,
            slots,
            branch_clauses,
            wild_slot,
        } => assemble_kind_lut_node(state, op, live, slots, branch_clauses, wild_slot, results),
        PendingSplit::Text {
            kind,
            binding_target_source,
            live,
            slots,
            branch_clauses,
            wild_slot,
        } => {
            let targets: Vec<TextBranchTarget> = slots
                .into_iter()
                .map(|item| TextBranchTarget {
                    word: item.word,
                    target: read_result(results, item.slot),
                })
                .collect();
            let key = build_text_split_key(kind, binding_target_source, targets, branch_clauses);
            let wildcard = read_result(results, wild_slot);
            state.alloc(TrieNode::Split { key, wildcard }, live)
        }
        PendingSplit::FirstByte {
            live,
            lut,
            bucket_slots,
            non_ascii_slot,
            wild_slot,
            branch_clauses,
        } => {
            let buckets: Vec<TrieId> = bucket_slots
                .into_iter()
                .map(|slot| read_result(results, slot))
                .collect();
            let non_ascii = read_result(results, non_ascii_slot);
            let wildcard = read_result(results, wild_slot);
            state.alloc(
                TrieNode::Split {
                    key: SplitKey::FirstByte(Box::new(FirstByteSplit {
                        lut: lut.0,
                        buckets: buckets.into_boxed_slice(),
                        non_ascii,
                        branch_clauses,
                    })),
                    wildcard,
                },
                live,
            )
        }
        PendingSplit::Binary {
            op,
            binding_target_source,
            live,
            next_slot,
            wild_slot,
        } => {
            let next = read_result(results, next_slot);
            let wildcard = read_result(results, wild_slot);
            let node = assemble_binary_node(op, binding_target_source, next, wildcard);
            state.alloc(node, live)
        }
        PendingSplit::Field(field_pending) => assemble_field_node(state, *field_pending, results),
        PendingSplit::ResetToRoot { live, next_slot } => {
            let next = read_result(results, next_slot);
            state.alloc(TrieNode::ResetToRoot { next }, live)
        }
    }
}

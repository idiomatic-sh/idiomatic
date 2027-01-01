//! Direct single-IR `DirectLeaf` / `ResumeLeaf` leaf patcher and `VmTail` pack emission.
//!
//! - Clauses with zero remaining VM work emit `DirectLeaf` directly with an empty `VmProgram`.
//! - Clauses with remaining VM work emit ONLY their unconsumed `VmTail` (zero root `DagAtom`s,
//!   zero pure always-descended `DagFieldEdge`s) and patch `ResumeLeaf` at `resume_pc = 0`.

use super::super::types::DraftClause;
use super::{dag_emit_vm_tables, vm};
use crate::direct_match::concepts::compiler_dag_ir::constants::MAX_IR_NODES;
use crate::direct_match::concepts::compiler_dag_ir::schema::ClauseIr;
use crate::direct_match::concepts::compiler_dag_ir::types::{FieldNodeMask, IrNodeIdx};
use crate::direct_match::concepts::compiler_trie::constants::NO_FIELD_BIND;
use crate::direct_match::concepts::compiler_trie::schema::{
    BuiltTries, FieldBindNode, LeafBindingRecord, LeafEntryBinding,
};
use crate::direct_match::concepts::compiler_trie::types::{FieldBindIdx, TrailSlot};
use crate::direct_match::concepts::compiler_vm::constants::{
    MAX_TRAIL_HOPS, NO_DENSE_NODE, NO_TRAIL_SLOT,
};
use crate::direct_match::concepts::compiler_vm::schema::{
    ClauseLeafPlan, CompiledNodeClause, DagTableCatalog, EmittedPackIr, LeafOverrideEntry,
    LeafPatchAcc, LeafPatchCounts, LiveSlots, PreparedLeafPatch, ResumePlanSpec, SlotNodeBind,
    TupleCheckBatch, VmCompileConfig,
};
use crate::direct_match::concepts::compiler_vm::types::{DenseNodeIdx, InternedId, PlanTableId};
use crate::direct_match::concepts::vm_ir::schema::{ClauseFastGate, SlotTarget};
use crate::direct_match::concepts::vm_ops::schema::VmOp;
use crate::direct_match::concepts::vm_trie::schema::{
    DIRECT_PLAN_ROOT_SLOT0, DagRegBind, DagResumeSpec, DagSlotBind, DirectLeafData, DirectPlan,
    DirectSlotBind, LeafOverride, MAX_DAG_RESUME_NODES, ResumeLeafData, TrieNode,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::DagCoverageSummary;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, Flag};
use std::mem;
use std::sync::Arc;

/// Construct an empty [`LeafPatchAcc`] with initialized deduplicating tables and scratch buffers.
pub(super) fn new_leaf_patch_acc() -> LeafPatchAcc {
    LeafPatchAcc {
        catalog: DagTableCatalog {
            direct_plans: Vec::new(),
            direct_map: FxHashMap::with_hasher(FxBuildHasher),
            resume_specs: Vec::new(),
            resume_map: FxHashMap::with_hasher(FxBuildHasher),
        },
        stream_field_nodes: Vec::new(),
        leaf_overrides: Vec::new(),
        current_overrides: Vec::with_capacity(8),
        direct_binds_buf: Vec::with_capacity(8),
        trail_indices_buf: Vec::with_capacity(MAX_DAG_RESUME_NODES),
        trail_to_dense: [NO_DENSE_NODE; 256],
        reg_binds_buf: Vec::with_capacity(MAX_DAG_RESUME_NODES),
        slot_binds_buf: Vec::with_capacity(MAX_DAG_RESUME_NODES),
        anc_nodes_buf: Vec::with_capacity(MAX_DAG_RESUME_NODES),
        counts: LeafPatchCounts {
            direct: Count(0),
            resume: Count(0),
            matcher: Count(0),
        },
    }
}

/// Intern `plan`, returning [`DIRECT_PLAN_ROOT_SLOT0`] for the trivial root-slot-0 fast path.
pub(super) fn intern_direct_plan(catalog: &mut DagTableCatalog, plan: DirectPlan) -> InternedId {
    if plan.captures_child == Flag::Lowered
        && let [
            DirectSlotBind {
                slot: 0,
                trail_idx: 0,
            },
        ] = plan.binds.as_ref()
    {
        return InternedId::Id(PlanTableId(DIRECT_PLAN_ROOT_SLOT0));
    }
    if let Some(&id) = catalog.direct_map.get(&plan) {
        return InternedId::Id(id);
    }
    let id = match u16::try_from(catalog.direct_plans.len()) {
        Ok(val) => PlanTableId(val),
        Err(..) => return InternedId::Full,
    };
    if id.0 == DIRECT_PLAN_ROOT_SLOT0 {
        return InternedId::Full;
    }
    let key = DirectPlan {
        binds: plan.binds.iter().copied().collect(),
        captures_child: plan.captures_child,
    };
    catalog.direct_map.extend([(key, id)]);
    catalog.direct_plans.push(plan);
    InternedId::Id(id)
}

/// Intern `spec` into the pack-wide `resume_specs` table.
pub(super) fn intern_resume_spec(catalog: &mut DagTableCatalog, spec: DagResumeSpec) -> InternedId {
    if let Some(&id) = catalog.resume_map.get(&spec) {
        return InternedId::Id(id);
    }
    let id = match u16::try_from(catalog.resume_specs.len()) {
        Ok(val) => PlanTableId(val),
        Err(..) => return InternedId::Full,
    };
    let key = DagResumeSpec {
        resume_pc: spec.resume_pc,
        trail_indices: spec.trail_indices.iter().copied().collect(),
        regs: spec.regs.iter().copied().collect(),
        slots: spec.slots.iter().copied().collect(),
        extra_anc_nodes: spec.extra_anc_nodes.iter().copied().collect(),
        probe_once: spec.probe_once,
        streams_child: spec.streams_child,
    };
    catalog.resume_map.extend([(key, id)]);
    catalog.resume_specs.push(spec);
    InternedId::Id(id)
}

/// Resolve `target_node` (`0` = root, `1..64` = field node) to its `DagTrail` slot index at one leaf.
fn resolve_node_trail(
    bindings: &[FieldBindNode],
    mut head: FieldBindIdx,
    target_node: IrNodeIdx,
) -> TrailSlot {
    if target_node.0 == 0 {
        return TrailSlot(0);
    }
    let mut guard = 0_usize;
    while head != NO_FIELD_BIND && guard < MAX_TRAIL_HOPS {
        guard += 1;
        let Ok(idx) = usize::try_from(head.0) else {
            break;
        };
        let Some(&node) = bindings.get(idx) else {
            break;
        };
        if node.field_node_idx == target_node {
            return node.trail_idx;
        }
        head = node.parent;
    }
    NO_TRAIL_SLOT
}

/// Collect `TrieNode::Field` arena indices along `head` whose `field_node_idx` is set in `mask`.
pub(super) fn collect_leaf_stream_field_tries(
    bindings: &[FieldBindNode],
    mut head: FieldBindIdx,
    mask: FieldNodeMask,
    acc: &mut LeafPatchAcc,
) -> Result<(), DirectCompileError> {
    if mask.0 == 0 {
        return Ok(());
    }
    let mut remaining = mask.0;
    let mut guard = 0_usize;
    while head != NO_FIELD_BIND {
        if guard >= MAX_TRAIL_HOPS {
            return Err(DirectCompileError::InvalidCapture);
        }
        guard += 1;
        let Ok(idx) = usize::try_from(head.0) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        let Some(&node) = bindings.get(idx) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        if usize::from(node.field_node_idx.0) < MAX_IR_NODES {
            let bit = 1_u64 << node.field_node_idx.0;
            if (mask.0 & bit) != 0 {
                acc.stream_field_nodes.push(node.trie_node_idx);
                remaining &= !bit;
            }
        }
        head = node.parent;
    }
    if remaining != 0 {
        return Err(DirectCompileError::InvalidCapture);
    }
    Ok(())
}

/// Assign or look up a dense local node ordinal (`0..MAX_DAG_RESUME_NODES`) for `trail_idx` in O(1).
pub(super) fn assign_dense_trail(acc: &mut LeafPatchAcc, trail_idx: TrailSlot) -> DenseNodeIdx {
    let slot_idx = usize::from(trail_idx.0);
    let existing = match acc.trail_to_dense.get(slot_idx) {
        Some(&dense) => dense,
        None => NO_DENSE_NODE,
    };
    if existing != NO_DENSE_NODE {
        return existing;
    }
    if acc.trail_indices_buf.len() >= MAX_DAG_RESUME_NODES {
        return NO_DENSE_NODE;
    }
    let dense = match u8::try_from(acc.trail_indices_buf.len()) {
        Ok(val) => DenseNodeIdx(val),
        Err(..) => return NO_DENSE_NODE,
    };
    acc.trail_indices_buf.push(trail_idx);
    if let Some(slot) = acc.trail_to_dense.get_mut(slot_idx) {
        *slot = dense;
    }
    dense
}

/// Resolve and intern a single `ClauseLeafPlan::Direct` entry at one leaf.
pub(super) fn patch_direct_entry(
    entry: LeafEntryBinding,
    binds: &[SlotNodeBind],
    stream_fields: FieldNodeMask,
    field_bindings: &[FieldBindNode],
    acc: &mut LeafPatchAcc,
) -> Result<LeafOverride, DirectCompileError> {
    acc.direct_binds_buf.clear();
    if acc.direct_binds_buf.capacity() > MAX_IR_NODES {
        acc.direct_binds_buf.shrink_to(MAX_IR_NODES);
    }
    let mut captures_child = Flag::Lowered;
    for &bind in binds {
        let trail_idx = resolve_node_trail(field_bindings, entry.field_bind_head, bind.node_idx);
        if trail_idx == NO_TRAIL_SLOT {
            return Err(DirectCompileError::InvalidCapture);
        }
        if trail_idx.0 > 0 {
            captures_child = Flag::Raised;
        }
        acc.direct_binds_buf.push(DirectSlotBind {
            slot: bind.slot.0,
            trail_idx: trail_idx.0,
        });
    }
    let direct_plan = DirectPlan {
        binds: acc.direct_binds_buf.drain(..).collect(),
        captures_child,
    };
    let InternedId::Id(plan_id) = intern_direct_plan(&mut acc.catalog, direct_plan) else {
        return Err(DirectCompileError::VmCapacityExceeded);
    };
    collect_leaf_stream_field_tries(field_bindings, entry.field_bind_head, stream_fields, acc)?;
    Ok(LeafOverride::Direct(plan_id.0))
}

/// Resolve and intern a single `ClauseLeafPlan::Resume` entry at one leaf.
pub(super) fn patch_resume_entry(
    entry: LeafEntryBinding,
    plan: &ResumePlanSpec,
    field_bindings: &[FieldBindNode],
    acc: &mut LeafPatchAcc,
) -> Result<LeafOverride, DirectCompileError> {
    acc.trail_indices_buf.clear();
    if acc.trail_indices_buf.capacity() > MAX_DAG_RESUME_NODES {
        acc.trail_indices_buf.shrink_to(MAX_DAG_RESUME_NODES);
    }
    acc.reg_binds_buf.clear();
    if acc.reg_binds_buf.capacity() > MAX_DAG_RESUME_NODES {
        acc.reg_binds_buf.shrink_to(MAX_DAG_RESUME_NODES);
    }
    acc.slot_binds_buf.clear();
    if acc.slot_binds_buf.capacity() > MAX_IR_NODES {
        acc.slot_binds_buf.shrink_to(MAX_IR_NODES);
    }
    acc.anc_nodes_buf.clear();
    if acc.anc_nodes_buf.capacity() > MAX_DAG_RESUME_NODES {
        acc.anc_nodes_buf.shrink_to(MAX_DAG_RESUME_NODES);
    }
    acc.trail_to_dense = [NO_DENSE_NODE; 256];
    for &bind in &plan.regs {
        let trail_idx = resolve_node_trail(field_bindings, entry.field_bind_head, bind.node_idx);
        if trail_idx == NO_TRAIL_SLOT {
            return Err(DirectCompileError::InvalidCapture);
        }
        let dense = assign_dense_trail(acc, trail_idx);
        if dense == NO_DENSE_NODE {
            return Err(DirectCompileError::VmCapacityExceeded);
        }
        acc.reg_binds_buf.push(DagRegBind {
            reg: bind.reg.0,
            node_idx: dense.0,
        });
    }
    for &bind in &plan.slots {
        let trail_idx = resolve_node_trail(field_bindings, entry.field_bind_head, bind.node_idx);
        if trail_idx == NO_TRAIL_SLOT {
            return Err(DirectCompileError::InvalidCapture);
        }
        let dense = assign_dense_trail(acc, trail_idx);
        if dense == NO_DENSE_NODE {
            return Err(DirectCompileError::VmCapacityExceeded);
        }
        acc.slot_binds_buf.push(DagSlotBind {
            slot: bind.slot.0,
            node_idx: dense.0,
        });
    }
    for &node_idx in &plan.ancs {
        let trail_idx = resolve_node_trail(field_bindings, entry.field_bind_head, node_idx);
        if trail_idx == NO_TRAIL_SLOT {
            return Err(DirectCompileError::InvalidCapture);
        }
        let dense = assign_dense_trail(acc, trail_idx);
        if dense == NO_DENSE_NODE {
            return Err(DirectCompileError::VmCapacityExceeded);
        }
        acc.anc_nodes_buf.push(dense);
    }
    let spec = DagResumeSpec {
        resume_pc: 0,
        trail_indices: acc.trail_indices_buf.drain(..).map(|t| t.0).collect(),
        regs: acc.reg_binds_buf.drain(..).collect(),
        slots: acc.slot_binds_buf.drain(..).collect(),
        extra_anc_nodes: acc.anc_nodes_buf.drain(..).map(|d| d.0).collect(),
        probe_once: plan.probe_once,
        streams_child: plan.streams_child,
    };
    let InternedId::Id(spec_id) = intern_resume_spec(&mut acc.catalog, spec) else {
        return Err(DirectCompileError::VmCapacityExceeded);
    };
    collect_leaf_stream_field_tries(
        field_bindings,
        entry.field_bind_head,
        plan.stream_fields,
        acc,
    )?;
    Ok(LeafOverride::Resume(spec_id.0))
}

/// Patch all entries of one leaf record into `acc.current_overrides`, failing loudly on invalid bindings.
pub(super) fn build_and_prepare_leaf_overrides(
    entries: &[LeafEntryBinding],
    leaf_plans: &[ClauseLeafPlan],
    field_bindings: &[FieldBindNode],
    acc: &mut LeafPatchAcc,
) -> Result<(), DirectCompileError> {
    acc.current_overrides.clear();
    if acc.current_overrides.capacity() > MAX_IR_NODES {
        acc.current_overrides.shrink_to(MAX_IR_NODES);
    }
    for &entry in entries {
        let Some(plan) = leaf_plans.get(usize::from(entry.cid.0)) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        match plan {
            ClauseLeafPlan::VmTail => {
                acc.counts.matcher.0 += 1;
            }
            ClauseLeafPlan::Direct {
                binds,
                stream_fields,
            } => {
                let leaf_override =
                    patch_direct_entry(entry, binds, *stream_fields, field_bindings, acc)?;
                acc.counts.direct.0 += 1;
                acc.current_overrides.push(LeafOverrideEntry {
                    cid: entry.cid,
                    leaf_override,
                });
            }
            ClauseLeafPlan::Resume(spec) => {
                let leaf_override = patch_resume_entry(entry, spec, field_bindings, acc)?;
                acc.counts.resume.0 += 1;
                acc.current_overrides.push(LeafOverrideEntry {
                    cid: entry.cid,
                    leaf_override,
                });
            }
        }
    }
    Ok(())
}

/// Patch one `TrieNode::SingleLeaf` or `TrieNode::Leaf` using prepared override metadata.
pub(super) fn patch_trie_leaf_node(
    node: &mut TrieNode,
    fast_gates: &[ClauseFastGate],
    leaf_overrides: &[LeafOverrideEntry],
    patch: PreparedLeafPatch,
) -> Result<(), DirectCompileError> {
    match (node, patch) {
        (
            node @ TrieNode::SingleLeaf { .. },
            PreparedLeafPatch::Single(LeafOverrideEntry {
                cid: override_cid,
                leaf_override: LeafOverride::Direct(plan_id),
            }),
        ) => {
            let TrieNode::SingleLeaf { cid, word, bit, .. } = *node else {
                return Err(DirectCompileError::InvalidCapture);
            };
            if override_cid.0 != cid {
                return Err(DirectCompileError::InvalidCapture);
            }
            let Some(&fg) = fast_gates.get(usize::from(cid)) else {
                return Err(DirectCompileError::InvalidCapture);
            };
            *node = TrieNode::DirectLeaf(DirectLeafData {
                cid,
                word,
                bit,
                gate: fg,
                plan_id,
            });
            Ok(())
        }
        (
            node @ TrieNode::SingleLeaf { .. },
            PreparedLeafPatch::Single(LeafOverrideEntry {
                cid: override_cid,
                leaf_override: LeafOverride::Resume(spec_id),
            }),
        ) => {
            let TrieNode::SingleLeaf { cid, word, bit, .. } = *node else {
                return Err(DirectCompileError::InvalidCapture);
            };
            if override_cid.0 != cid {
                return Err(DirectCompileError::InvalidCapture);
            }
            let Some(&fg) = fast_gates.get(usize::from(cid)) else {
                return Err(DirectCompileError::InvalidCapture);
            };
            *node = TrieNode::ResumeLeaf(ResumeLeafData {
                cid,
                word,
                bit,
                gate: fg,
                spec_id,
            });
            Ok(())
        }
        (TrieNode::Leaf(multi), PreparedLeafPatch::Multi { start, len }) => {
            let Ok(lo) = usize::try_from(start) else {
                return Err(DirectCompileError::InvalidCapture);
            };
            let Some(hi) = lo.checked_add(usize::from(len)) else {
                return Err(DirectCompileError::InvalidCapture);
            };
            let Some(entries) = leaf_overrides.get(lo..hi) else {
                return Err(DirectCompileError::InvalidCapture);
            };
            dag_emit_vm_tables::validate_multi_leaf_overrides(&multi.clauses, fast_gates, entries)?;
            multi.overrides_start = start;
            multi.overrides_len = len;
            Ok(())
        }
        (
            TrieNode::SingleLeaf { .. }
            | TrieNode::Leaf(_)
            | TrieNode::DirectLeaf(_)
            | TrieNode::ResumeLeaf(_)
            | TrieNode::Split { .. }
            | TrieNode::Field { .. }
            | TrieNode::ChildKind { .. }
            | TrieNode::ChildFactScan(_)
            | TrieNode::Parent { .. }
            | TrieNode::ResetToRoot { .. },
            PreparedLeafPatch::Single(_) | PreparedLeafPatch::Multi { .. },
        ) => Err(DirectCompileError::InvalidCapture),
    }
}

/// Intersect `consumed_fields` across all leaves reached by each clause.
fn compute_always_fields(
    clause_count: Count,
    leaf_bindings: &[LeafBindingRecord],
) -> Vec<FieldNodeMask> {
    let mut seen_leaf = vec![Flag::Lowered; clause_count.0];
    let mut always_fields = vec![FieldNodeMask(0); clause_count.0];
    for entry in leaf_bindings
        .iter()
        .flat_map(|record| record.entries.iter())
    {
        let idx = usize::from(entry.cid.0);
        if let (Some(seen), Some(mask)) = (seen_leaf.get_mut(idx), always_fields.get_mut(idx)) {
            if *seen == Flag::Lowered {
                *seen = Flag::Raised;
                *mask = entry.consumed_fields;
            } else {
                mask.0 &= entry.consumed_fields.0;
            }
        }
    }
    always_fields
}

/// Return `Flag::Raised` iff `plan` + `vm_ops` bind capture slot `0` strictly on root node `0`.
fn plan_binds_slot0_only_on_root(plan: &ClauseLeafPlan, vm_ops: &[VmOp]) -> Flag {
    let mut saw_slot0 = Flag::Lowered;
    match plan {
        ClauseLeafPlan::Direct { binds, .. } => {
            for bind in binds {
                if bind.slot.0 == 0 {
                    if bind.node_idx.0 != 0 {
                        return Flag::Lowered;
                    }
                    saw_slot0 = Flag::Raised;
                }
            }
            return saw_slot0;
        }
        ClauseLeafPlan::Resume(spec) => {
            for bind in &spec.slots {
                if bind.slot.0 == 0 {
                    if bind.node_idx.0 != 0 {
                        return Flag::Lowered;
                    }
                    saw_slot0 = Flag::Raised;
                }
            }
        }
        ClauseLeafPlan::VmTail => {}
    }
    for op in vm_ops {
        if let VmOp::CaptureWhole { reg, slot } = op
            && slot.0 == 0
        {
            if *reg != 0 {
                return Flag::Lowered;
            }
            saw_slot0 = Flag::Raised;
        } else if let VmOp::CapturePattern {
            reg,
            slot: SlotTarget::Slot(slot),
            ..
        } = op
            && slot.0 == 0
        {
            if *reg != 0 {
                return Flag::Lowered;
            }
            saw_slot0 = Flag::Raised;
        } else {
            // Non-slot-0 operations do not bind finding identity slot 0.
        }
    }
    saw_slot0
}

/// Patch all finalized trie leaf nodes and mark streamed `TrieNode::Field` nodes in `built`.
pub(super) fn patch_built_trie_leaves(
    built: &mut BuiltTries,
    leaf_plans: &[ClauseLeafPlan],
    fast_gates: &[ClauseFastGate],
) -> Result<LeafPatchAcc, DirectCompileError> {
    let mut acc = new_leaf_patch_acc();
    let leaf_bindings = mem::take(&mut built.leaf_bindings);
    for record in &leaf_bindings {
        let Ok(arena_idx) = usize::try_from(record.leaf_id.0) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        build_and_prepare_leaf_overrides(
            &record.entries,
            leaf_plans,
            &built.field_bindings,
            &mut acc,
        )?;
        if acc.current_overrides.is_empty() {
            match built.arena.get(arena_idx) {
                Some(TrieNode::Leaf(multi)) => {
                    dag_emit_vm_tables::validate_multi_leaf_overrides(
                        &multi.clauses,
                        fast_gates,
                        &[],
                    )?;
                }
                Some(TrieNode::SingleLeaf { cid, .. }) => {
                    if fast_gates.get(usize::from(*cid)).is_none() {
                        return Err(DirectCompileError::InvalidCapture);
                    }
                }
                _ => return Err(DirectCompileError::InvalidCapture),
            }
            continue;
        }
        let patch = match built.arena.get(arena_idx) {
            Some(TrieNode::Leaf(multi)) => dag_emit_vm_tables::commit_multi_leaf_overrides(
                &multi.clauses,
                fast_gates,
                &mut acc,
            )?,
            Some(TrieNode::SingleLeaf { .. }) => match acc.current_overrides.as_slice() {
                [only] => PreparedLeafPatch::Single(*only),
                _ => return Err(DirectCompileError::InvalidCapture),
            },
            _ => return Err(DirectCompileError::InvalidCapture),
        };
        let Some(node) = built.arena.get_mut(arena_idx) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        patch_trie_leaf_node(node, fast_gates, &acc.leaf_overrides, patch)?;
    }
    for field_idx in mem::take(&mut acc.stream_field_nodes) {
        let Ok(idx) = usize::try_from(field_idx.0) else {
            return Err(DirectCompileError::InvalidCapture);
        };
        let Some(TrieNode::Field {
            stream_children, ..
        }) = built.arena.get_mut(idx)
        else {
            return Err(DirectCompileError::InvalidCapture);
        };
        *stream_children = Flag::Raised;
    }
    Ok(acc)
}

/// Emit `VmTail` bytecode directly from [`ClauseIr`] and patch `DirectLeaf`/`ResumeLeaf` onto `built`.
pub(super) fn emit_vm_tails_and_patch_leaves(
    drafts: Vec<DraftClause>,
    clause_irs: Vec<ClauseIr>,
    built: &mut BuiltTries,
    fast_gates: &[ClauseFastGate],
    node_kinds: KindMask,
) -> Result<EmittedPackIr, DirectCompileError> {
    let clause_count = Count(drafts.len());
    let always_fields = compute_always_fields(clause_count, &built.leaf_bindings);
    let mut clauses = Vec::with_capacity(clause_count.0);
    let mut leaf_plans: Vec<ClauseLeafPlan> = Vec::with_capacity(clause_count.0);
    for (idx, (mut draft, ir)) in drafts.into_iter().zip(clause_irs).enumerate() {
        match ir {
            ClauseIr::Node(mut node_ir) => {
                let root_needles = mem::take(&mut node_ir.root_needles);
                let always = match always_fields.get(idx) {
                    Some(&mask) => mask,
                    None => FieldNodeMask(0),
                };
                let CompiledNodeClause { vm, plan } =
                    dag_emit_vm_tables::compile_node_clause_ir(*node_ir, always, node_kinds)?;
                draft.clause.vm = vm;
                draft.clause.root_needles = root_needles;
                clauses.push(draft.clause);
                leaf_plans.push(plan);
            }
            ClauseIr::NonDag {
                live_slots,
                tuple_checks,
                owner_dep_slots,
                track_anc_all,
                ..
            } => {
                let vm_prog = vm::compile_vm(
                    &mut draft.root,
                    VmCompileConfig {
                        track_anc_all,
                        owner_dep_slots,
                        node_kinds,
                        live_slots: LiveSlots::Active(live_slots),
                    },
                    TupleCheckBatch::Checks(tuple_checks),
                )?;
                draft.clause.vm = vm_prog;
                draft.clause.root_needles = mem::take(&mut draft.root.required_needles);
                clauses.push(draft.clause);
                leaf_plans.push(ClauseLeafPlan::VmTail);
            }
        }
    }

    let acc = patch_built_trie_leaves(built, &leaf_plans, fast_gates)?;
    let slot0_only_on_root: Box<[Flag]> = leaf_plans
        .iter()
        .zip(&clauses)
        .map(|(plan, clause)| plan_binds_slot0_only_on_root(plan, &clause.vm.ops))
        .collect::<Vec<_>>()
        .into_boxed_slice();

    Ok(EmittedPackIr {
        clauses,
        direct_plans: acc.catalog.direct_plans.into_boxed_slice(),
        resume_specs: acc.catalog.resume_specs.into_boxed_slice(),
        leaf_overrides: acc.leaf_overrides.into_boxed_slice(),
        slot0_only_on_root,
        coverage: DagCoverageSummary {
            direct_leaf_entries: acc.counts.direct,
            resume_leaf_entries: acc.counts.resume,
            matcher_leaf_entries: acc.counts.matcher,
            unfused_dag_required: Arc::from([]),
        },
    })
}

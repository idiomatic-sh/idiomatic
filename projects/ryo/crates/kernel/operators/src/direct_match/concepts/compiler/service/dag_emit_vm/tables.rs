//! Interning and leaf-override patching for `DirectLeaf` and `ResumeLeaf` tables.

use super::ClauseLeafPlan;
use crate::direct_match::concepts::compiler::service::dag_ir::{NodeClauseIr, ShapeIr};
use crate::direct_match::concepts::compiler::types::{
    FieldBindNode, LeafEntryBinding, NO_FIELD_BIND,
};
use crate::direct_match::concepts::vm_ir::schema::{AxisExec, ClauseFastGate, SlotTarget};
use crate::direct_match::concepts::vm_ir::trie::{
    DIRECT_PLAN_ROOT_SLOT0, DagRegBind, DagResumeSpec, DagSlotBind, DirectLeafData, DirectPlan,
    DirectSlotBind, LeafOverride, MAX_DAG_RESUME_NODES, ResumeLeafData, TrieNode,
};
use rustc_hash::FxHashMap;
use ryo_language::Flag;

/// Compute `has_vm_work` for `node_idx` under `valid_fields` (bitmask of always-descended field nodes).
pub(super) fn subtree_has_vm_work(nodes: &[ShapeIr], node_idx: usize, valid_fields: u64) -> Flag {
    let Some(node) = nodes.get(node_idx) else {
        return Flag::Lowered;
    };
    if node.has_local_vm_work == Flag::Raised {
        return Flag::Raised;
    }
    for edge in &node.dag_fields {
        let bit = 1_u64 << edge.child_idx;
        if (valid_fields & bit) == 0 {
            return Flag::Raised;
        }
        if subtree_has_vm_work(nodes, usize::from(edge.child_idx), valid_fields) == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Return `Flag::Raised` iff `node_idx` or any `valid_fields` descendant binds an inline capture.
pub(super) fn subtree_has_inline_capture(
    nodes: &[ShapeIr],
    node_idx: usize,
    valid_fields: u64,
) -> Flag {
    let Some(node) = nodes.get(node_idx) else {
        return Flag::Lowered;
    };
    if !matches!(node.whole_capture, SlotTarget::Absent) {
        return Flag::Raised;
    }
    for edge in &node.dag_fields {
        let cidx = usize::from(edge.child_idx);
        if (valid_fields & (1_u64 << cidx)) != 0
            && subtree_has_inline_capture(nodes, cidx, valid_fields) == Flag::Raised
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Clear `node_idx` and all its descendant `dag_fields` bits from `mask`.
pub(super) fn clear_subtree_bits(nodes: &[ShapeIr], node_idx: usize, mask: &mut u64) {
    if node_idx < 64 {
        *mask &= !(1_u64 << node_idx);
    }
    if let Some(node) = nodes.get(node_idx) {
        for edge in &node.dag_fields {
            clear_subtree_bits(nodes, usize::from(edge.child_idx), mask);
        }
    }
}

/// Return `Flag::Raised` iff any node outside `excluded_root`'s subtree has remaining VM work.
fn has_vm_work_outside(
    nodes: &[ShapeIr],
    excluded_root: usize,
    valid: u64,
    has_tuple_checks: Flag,
) -> Flag {
    if has_tuple_checks == Flag::Raised {
        return Flag::Raised;
    }
    let mut excluded_mask = 0_u64;
    let mut stack = vec![excluded_root];
    while let Some(idx) = stack.pop() {
        if idx < 64 {
            excluded_mask |= 1_u64 << idx;
        }
        if let Some(node) = nodes.get(idx) {
            for edge in &node.dag_fields {
                let cidx = usize::from(edge.child_idx);
                if (valid & (1_u64 << cidx)) != 0 {
                    stack.push(cidx);
                }
            }
        }
    }
    for (idx, node) in nodes.iter().enumerate() {
        let is_valid = idx == 0 || (valid & (1_u64 << idx)) != 0;
        if !is_valid || (idx < 64 && (excluded_mask & (1_u64 << idx)) != 0) {
            continue;
        }
        if node.has_local_vm_work == Flag::Raised {
            return Flag::Raised;
        }
        if node
            .dag_fields
            .iter()
            .any(|edge| (valid & (1_u64 << edge.child_idx)) == 0)
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Prune `always_fields` to a sound prefix tree respecting parent closure and `track_anc` scoping.
pub(super) fn prune_valid_fields(ir: &NodeClauseIr, mut valid: u64) -> u64 {
    let nodes = ir.nodes.as_ref();
    let has_tuple_checks = if ir.tuple_checks.is_empty() {
        Flag::Lowered
    } else {
        Flag::Raised
    };
    for idx in 0..nodes.len() {
        let parent_valid = idx == 0 || (valid & (1_u64 << idx)) != 0;
        if !parent_valid {
            clear_subtree_bits(nodes, idx, &mut valid);
        }
    }
    let mut changed = Flag::Raised;
    while changed == Flag::Raised {
        changed = Flag::Lowered;
        for idx in 0..nodes.len() {
            if idx != 0 && (valid & (1_u64 << idx)) == 0 {
                continue;
            }
            let Some(node) = nodes.get(idx) else {
                continue;
            };
            for edge in &node.dag_fields {
                let cidx = usize::from(edge.child_idx);
                if (valid & (1_u64 << cidx)) == 0 || edge.track_anc == Flag::Lowered {
                    continue;
                }
                if subtree_has_vm_work(nodes, cidx, valid) == Flag::Lowered {
                    continue;
                }
                if has_vm_work_outside(nodes, cidx, valid, has_tuple_checks) == Flag::Raised {
                    clear_subtree_bits(nodes, cidx, &mut valid);
                    changed = Flag::Raised;
                }
            }
        }
    }
    valid
}

/// Collect bitmask of `StreamExists` field nodes in `valid` (plus all their ancestor fields).
pub(super) fn collect_stream_fields(nodes: &[ShapeIr], node_idx: usize, valid: u64) -> (Flag, u64) {
    let Some(node) = nodes.get(node_idx) else {
        return (Flag::Lowered, 0);
    };
    let mut any_stream = Flag::Lowered;
    let mut mask = 0_u64;
    for edge in &node.dag_fields {
        let cidx = usize::from(edge.child_idx);
        if (valid & (1_u64 << cidx)) == 0 {
            continue;
        }
        let (child_stream, child_mask) = collect_stream_fields(nodes, cidx, valid);
        if edge.exec == AxisExec::StreamExists || child_stream == Flag::Raised {
            any_stream = Flag::Raised;
            mask |= (1_u64 << cidx) | child_mask;
        }
    }
    (any_stream, mask)
}

/// Collect `(slot_u16, node_idx)` whole-node captures across `nodes[0]` and `valid` fields.
pub(super) fn collect_direct_captures(
    nodes: &[ShapeIr],
    node_idx: usize,
    valid: u64,
    out: &mut Vec<(u16, u16)>,
) -> Flag {
    let Some(node) = nodes.get(node_idx) else {
        return Flag::Raised;
    };
    if let SlotTarget::Slot(slot) = node.whole_capture {
        let (Ok(slot_u16), Ok(node_u16)) = (u16::try_from(slot.0), u16::try_from(node_idx)) else {
            return Flag::Lowered;
        };
        out.push((slot_u16, node_u16));
    }
    for edge in &node.dag_fields {
        let cidx = usize::from(edge.child_idx);
        if (valid & (1_u64 << cidx)) != 0
            && collect_direct_captures(nodes, cidx, valid, out) == Flag::Lowered
        {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Iteratively compute the maximum VM register nesting depth required under `shape`.
fn iterative_compiled_shape_depth(
    root: &crate::direct_match::schema::internal::CompiledShape,
) -> usize {
    let mut max_depth = 0_usize;
    let mut stack: Vec<(&crate::direct_match::schema::internal::CompiledShape, usize)> =
        vec![(root, 0)];
    while let Some((shape, depth)) = stack.pop() {
        if depth > max_depth {
            max_depth = depth;
        }
        for edge in &shape.edges {
            stack.push((&edge.target, depth + 1));
        }
    }
    max_depth
}

/// Conservatively estimate maximum simultaneous VM registers (`reserved + edge nesting`) for `valid`.
pub(super) fn estimate_resume_peak_regs(
    nodes: &[ShapeIr],
    valid: u64,
    can_capture_inline: Flag,
) -> usize {
    let mut reserved = 1_usize;
    let mut max_extra = 0_usize;
    let mut stack: Vec<(usize, usize)> = vec![(0, 0)];
    while let Some((idx, unconsumed_depth)) = stack.pop() {
        let Some(node) = nodes.get(idx) else {
            continue;
        };
        let is_valid_child = idx != 0 && (valid & (1_u64 << idx)) != 0;
        let has_unconsumed = node
            .dag_fields
            .iter()
            .any(|edge| (valid & (1_u64 << edge.child_idx)) == 0);
        let pre_captured = valid != 0
            && can_capture_inline == Flag::Raised
            && matches!(node.whole_capture, SlotTarget::Slot(_));
        let needs_reg = node.has_local_vm_work == Flag::Raised
            || has_unconsumed
            || (!pre_captured
                && node.vm_shape.capture != ryo_plan::pattern_plan::types::CaptureMode::Local);
        if is_valid_child && needs_reg {
            reserved += 1;
        }
        let shape_depth = iterative_compiled_shape_depth(&node.vm_shape);
        let total_here = unconsumed_depth + shape_depth;
        if total_here > max_extra {
            max_extra = total_here;
        }
        for edge in &node.dag_fields {
            let cidx = usize::from(edge.child_idx);
            if (valid & (1_u64 << cidx)) != 0 {
                let child_has_work = subtree_has_vm_work(nodes, cidx, valid);
                let child_has_cap = subtree_has_inline_capture(nodes, cidx, valid);
                if child_has_work == Flag::Raised || child_has_cap == Flag::Raised {
                    stack.push((cidx, 0));
                }
            } else {
                stack.push((cidx, unconsumed_depth + 1));
            }
        }
    }
    reserved + max_extra
}

/// Outcome of interning a `DirectPlan` or `DagResumeSpec`.
#[derive(Clone, Copy)]
pub(super) enum InternedId {
    /// Table capacity exhausted.
    Full,
    /// Assigned 16-bit table index (or [`DIRECT_PLAN_ROOT_SLOT0`]).
    Id(u16),
}

/// Deduplicating interner for `DirectPlan` and `DagResumeSpec` tables.
pub(super) struct DagTableInterner {
    /// Interned `DirectPlan` table.
    pub(super) direct_plans: Vec<DirectPlan>,
    /// Lookup map for `DirectPlan` deduplication.
    direct_map: FxHashMap<DirectPlan, u16>,
    /// Interned `DagResumeSpec` table.
    pub(super) resume_specs: Vec<DagResumeSpec>,
    /// Lookup map for `DagResumeSpec` deduplication.
    resume_map: FxHashMap<DagResumeSpec, u16>,
}

impl DagTableInterner {
    /// Construct an empty interner.
    pub(super) fn new() -> Self {
        Self {
            direct_plans: Vec::new(),
            direct_map: FxHashMap::default(),
            resume_specs: Vec::new(),
            resume_map: FxHashMap::default(),
        }
    }

    /// Intern `plan`, returning [`DIRECT_PLAN_ROOT_SLOT0`] for the trivial root-slot-0 fast path.
    fn intern_direct(&mut self, plan: DirectPlan) -> InternedId {
        if plan.captures_child == Flag::Lowered
            && let [
                DirectSlotBind {
                    slot: 0,
                    trail_idx: 0,
                },
            ] = plan.binds.as_ref()
        {
            return InternedId::Id(DIRECT_PLAN_ROOT_SLOT0);
        }
        if let Some(&id) = self.direct_map.get(&plan) {
            return InternedId::Id(id);
        }
        let Ok(id) = u16::try_from(self.direct_plans.len()) else {
            return InternedId::Full;
        };
        if id == DIRECT_PLAN_ROOT_SLOT0 {
            return InternedId::Full;
        }
        self.direct_map.extend([(plan.clone(), id)]);
        self.direct_plans.push(plan);
        InternedId::Id(id)
    }

    /// Intern `spec` into the pack-wide `resume_specs` table.
    fn intern_resume(&mut self, spec: DagResumeSpec) -> InternedId {
        if let Some(&id) = self.resume_map.get(&spec) {
            return InternedId::Id(id);
        }
        let Ok(id) = u16::try_from(self.resume_specs.len()) else {
            return InternedId::Full;
        };
        self.resume_map.extend([(spec.clone(), id)]);
        self.resume_specs.push(spec);
        InternedId::Id(id)
    }
}

/// Resolve `target_node` (`0` = root, `1..64` = field node) to its `DagTrail` slot index at one leaf.
fn resolve_node_trail(bindings: &[FieldBindNode], mut head: u32, target_node: u16) -> u8 {
    if target_node == 0 {
        return 0;
    }
    let mut guard = 0_usize;
    while head != NO_FIELD_BIND && guard < 128 {
        guard += 1;
        let Ok(idx) = usize::try_from(head) else {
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
    u8::MAX
}

/// Collect `TrieNode::Field` arena indices along `head` whose `field_node_idx` is set in `mask`.
fn collect_leaf_stream_field_tries(
    bindings: &[FieldBindNode],
    mut head: u32,
    mask: u64,
    out: &mut Vec<u32>,
) {
    if mask == 0 {
        return;
    }
    let mut guard = 0_usize;
    while head != NO_FIELD_BIND && guard < 128 {
        guard += 1;
        let Ok(idx) = usize::try_from(head) else {
            break;
        };
        let Some(&node) = bindings.get(idx) else {
            break;
        };
        if node.field_node_idx < 64 && (mask & (1_u64 << node.field_node_idx)) != 0 {
            out.push(node.trie_node_idx);
        }
        head = node.parent;
    }
}

/// Intern `trail_idx` into `trail_indices` (capped at `MAX_DAG_RESUME_NODES`), returning dense `node_idx`.
fn intern_trail(trail_indices: &mut Vec<u8>, trail_idx: u8) -> u8 {
    if let Some(pos) = trail_indices.iter().position(|&item| item == trail_idx) {
        return u8::try_from(pos).unwrap_or(u8::MAX);
    }
    if trail_indices.len() >= MAX_DAG_RESUME_NODES {
        return u8::MAX;
    }
    let Ok(idx) = u8::try_from(trail_indices.len()) else {
        return u8::MAX;
    };
    trail_indices.push(trail_idx);
    idx
}

/// Leaf-level patch tallies accumulated across all `DecisionDag` leaves.
pub(super) struct LeafPatchCounts {
    /// Count of leaf entries upgraded to `DirectLeaf`.
    pub(super) direct: usize,
    /// Count of leaf entries upgraded to `ResumeLeaf`.
    pub(super) resume: usize,
    /// Count of node-only leaf entries executing via `VmTail` matcher.
    pub(super) matcher: usize,
}

/// Outcome of attempting to build a per-leaf override for one clause entry.
enum EntryOverride {
    /// Entry remains on the standard `VmTail` matcher path.
    None,
    /// Entry upgraded to a `DirectLeaf` or `ResumeLeaf` override.
    Override(LeafOverride),
}

/// Resolve and intern a single `ClauseLeafPlan::Direct` entry at one leaf.
fn patch_direct_entry(
    entry: LeafEntryBinding,
    binds: &[(u16, u16)],
    stream_fields: u64,
    field_bindings: &[FieldBindNode],
    interner: &mut DagTableInterner,
    stream_field_nodes: &mut Vec<u32>,
) -> EntryOverride {
    let mut resolved: Vec<DirectSlotBind> = Vec::with_capacity(binds.len());
    for &(slot, node_idx) in binds {
        let trail_idx = resolve_node_trail(field_bindings, entry.field_bind_head, node_idx);
        if trail_idx == u8::MAX {
            return EntryOverride::None;
        }
        resolved.push(DirectSlotBind { slot, trail_idx });
    }
    let captures_child = if resolved.iter().any(|bind| bind.trail_idx > 0) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let direct_plan = DirectPlan {
        binds: resolved.into_boxed_slice(),
        captures_child,
    };
    let InternedId::Id(plan_id) = interner.intern_direct(direct_plan) else {
        return EntryOverride::None;
    };
    collect_leaf_stream_field_tries(
        field_bindings,
        entry.field_bind_head,
        stream_fields,
        stream_field_nodes,
    );
    EntryOverride::Override(LeafOverride::Direct(plan_id))
}

/// Resolve and intern a single `ClauseLeafPlan::Resume` entry at one leaf.
fn patch_resume_entry(
    entry: LeafEntryBinding,
    plan: &super::ResumePlanSpec,
    field_bindings: &[FieldBindNode],
    interner: &mut DagTableInterner,
    stream_field_nodes: &mut Vec<u32>,
) -> EntryOverride {
    let mut trail_indices: Vec<u8> = Vec::with_capacity(MAX_DAG_RESUME_NODES);
    let mut reg_binds: Vec<DagRegBind> = Vec::with_capacity(plan.regs.len());
    let mut slot_binds: Vec<DagSlotBind> = Vec::with_capacity(plan.slots.len());
    let mut anc_nodes: Vec<u8> = Vec::with_capacity(plan.ancs.len());
    for &(reg, node_idx) in &plan.regs {
        let trail_idx = resolve_node_trail(field_bindings, entry.field_bind_head, node_idx);
        if trail_idx == u8::MAX {
            return EntryOverride::None;
        }
        let dense = intern_trail(&mut trail_indices, trail_idx);
        if dense == u8::MAX {
            return EntryOverride::None;
        }
        reg_binds.push(DagRegBind {
            reg,
            node_idx: dense,
        });
    }
    for &(slot, node_idx) in &plan.slots {
        let trail_idx = resolve_node_trail(field_bindings, entry.field_bind_head, node_idx);
        if trail_idx == u8::MAX {
            return EntryOverride::None;
        }
        let dense = intern_trail(&mut trail_indices, trail_idx);
        if dense == u8::MAX {
            return EntryOverride::None;
        }
        slot_binds.push(DagSlotBind {
            slot,
            node_idx: dense,
        });
    }
    for &node_idx in &plan.ancs {
        let trail_idx = resolve_node_trail(field_bindings, entry.field_bind_head, node_idx);
        if trail_idx == u8::MAX {
            return EntryOverride::None;
        }
        let dense = intern_trail(&mut trail_indices, trail_idx);
        if dense == u8::MAX {
            return EntryOverride::None;
        }
        anc_nodes.push(dense);
    }
    let spec = DagResumeSpec {
        resume_pc: 0,
        trail_indices: trail_indices.into_boxed_slice(),
        regs: reg_binds.into_boxed_slice(),
        slots: slot_binds.into_boxed_slice(),
        extra_anc_nodes: anc_nodes.into_boxed_slice(),
        probe_once: plan.probe_once,
        streams_child: plan.streams_child,
    };
    let InternedId::Id(spec_id) = interner.intern_resume(spec) else {
        return EntryOverride::None;
    };
    collect_leaf_stream_field_tries(
        field_bindings,
        entry.field_bind_head,
        plan.stream_fields,
        stream_field_nodes,
    );
    EntryOverride::Override(LeafOverride::Resume(spec_id))
}

/// Patch all entries of one leaf record into `overrides` and update `counts`.
pub(super) fn build_leaf_overrides(
    entries: &[LeafEntryBinding],
    leaf_plans: &[ClauseLeafPlan],
    field_bindings: &[FieldBindNode],
    interner: &mut DagTableInterner,
    stream_field_nodes: &mut Vec<u32>,
    counts: &mut LeafPatchCounts,
) -> Vec<(u16, LeafOverride)> {
    let mut overrides: Vec<(u16, LeafOverride)> = Vec::new();
    for &entry in entries {
        let Some(plan) = leaf_plans.get(usize::from(entry.cid)) else {
            continue;
        };
        match plan {
            ClauseLeafPlan::VmTail { is_node_only } => {
                if *is_node_only == Flag::Raised {
                    counts.matcher += 1;
                }
            }
            ClauseLeafPlan::Direct {
                binds,
                stream_fields,
            } => {
                if let EntryOverride::Override(ov) = patch_direct_entry(
                    entry,
                    binds,
                    *stream_fields,
                    field_bindings,
                    interner,
                    stream_field_nodes,
                ) {
                    counts.direct += 1;
                    overrides.push((entry.cid, ov));
                }
            }
            ClauseLeafPlan::Resume(spec) => {
                if let EntryOverride::Override(ov) =
                    patch_resume_entry(entry, spec, field_bindings, interner, stream_field_nodes)
                {
                    counts.resume += 1;
                    overrides.push((entry.cid, ov));
                }
            }
        }
    }
    overrides
}

/// Apply sorted `overrides` onto one arena leaf node (upgrading `SingleLeaf` or attaching `Leaf` slice).
pub(super) fn apply_leaf_overrides(
    node: &mut TrieNode,
    fast_gates: &[ClauseFastGate],
    overrides: &mut [(u16, LeafOverride)],
    leaf_overrides: &mut Vec<(u16, LeafOverride)>,
) {
    match node {
        TrieNode::SingleLeaf {
            cid,
            word,
            bit,
            gate,
        } => {
            let fg = fast_gates.get(usize::from(*cid)).copied().unwrap_or(*gate);
            if let Some(&(_, LeafOverride::Direct(plan_id))) = overrides.first() {
                *node = TrieNode::DirectLeaf(DirectLeafData {
                    cid: *cid,
                    word: *word,
                    bit: *bit,
                    gate: fg,
                    plan_id,
                });
            } else if let Some(&(_, LeafOverride::Resume(spec_id))) = overrides.first() {
                *node = TrieNode::ResumeLeaf(ResumeLeafData {
                    cid: *cid,
                    word: *word,
                    bit: *bit,
                    gate: fg,
                    spec_id,
                });
            } else {
                *gate = fg;
            }
        }
        TrieNode::Leaf(multi) => {
            overrides.sort_unstable_by_key(|&(cid, _)| cid);
            if let (Ok(start), Ok(len)) = (
                u32::try_from(leaf_overrides.len()),
                u16::try_from(overrides.len()),
            ) {
                leaf_overrides.extend_from_slice(overrides);
                multi.overrides_start = start;
                multi.overrides_len = len;
            }
        }
        TrieNode::DirectLeaf(_)
        | TrieNode::ResumeLeaf(_)
        | TrieNode::Split { .. }
        | TrieNode::Field { .. }
        | TrieNode::ChildKind { .. }
        | TrieNode::ChildFactScan(_)
        | TrieNode::Parent { .. }
        | TrieNode::ResetToRoot { .. } => {}
    }
}

//! Post-VM decision-DAG leaf patcher promoting proven prefixes into `DirectLeaf` and `ResumeLeaf`.

mod verify;

use self::verify::{
    FieldOpMatch, FieldStepLookup, InternedTrail, OpEdgeLookup, collect_live_in_regs,
    find_field_edge_before_barrier, intern_resume_trail, local_op_is_proven, lookup_op_edge,
    reconstruct_path, rest_only_end_or_emit, unpack_field_op,
};
use super::super::types::local::VmOpMap;
use super::super::types::{BuiltTries, DagPathNode};
use crate::direct_match::concepts::vm_ir::ops::VmOp;
use crate::direct_match::concepts::vm_ir::schema::{AncScope, AxisExec, ClauseFastGate};
use crate::direct_match::concepts::vm_ir::trie::{
    DIRECT_PLAN_ROOT_SLOT0, DagRegBind, DagResumeSpec, DagSlotBind, DirectLeafData, DirectPlan,
    DirectSlotBind, LeafOverride, MAX_DAG_RESUME_NODES, ResumeLeafData, TrieNode,
};
use crate::direct_match::schema::CompiledClause;
use crate::direct_match::schema::internal::{MAX_VM_REGS, TokenRootPresence};
use rustc_hash::FxHashMap;
use ryo_language::Flag;

/// Deduplicated direct-emit plans, resume specs, and leaf overrides produced by `patch_dag_leaves`.
pub(super) struct PatchedDagTables {
    /// Direct-emit slot-binding plans indexed by `plan_id`.
    pub(super) direct_plans: Box<[DirectPlan]>,
    /// Prefix-handoff resume specs indexed by `spec_id`.
    pub(super) resume_specs: Box<[DagResumeSpec]>,
    /// Flat arena of sorted `(cid, LeafOverride)` slices indexed by `MultiLeafData`.
    pub(super) leaf_overrides: Box<[(u16, LeafOverride)]>,
}

/// Outcome of interning a `DirectPlan` or `DagResumeSpec` into `DagTableInterner`.
#[derive(Clone, Copy)]
enum InternedId {
    /// Table capacity exhausted.
    Full,
    /// Assigned 16-bit table index (or [`DIRECT_PLAN_ROOT_SLOT0`]).
    Id(u16),
}

/// Active open `FieldNode`/`FieldNodeMulti` frame during prefix matching.
#[derive(Clone, Copy)]
struct OpenPrefixFrame {
    /// Program counter of the matching `VmOp::EndSub`.
    end_pc: usize,
    /// Raised iff this frame pushed `src_trail` onto `anc_trails`.
    pushed_anc: Flag,
}

/// Checkpoint snapshot for rolling back speculative prefix advancement when an open frame cannot stay open.
#[derive(Clone)]
struct PrefixCheckpoint {
    /// Program counter at checkpoint.
    pc: usize,
    /// Register-to-trail mapping at checkpoint.
    reg_to_trail: [u8; MAX_VM_REGS],
    /// Pre-captured slots length at checkpoint.
    pre_captures_len: usize,
    /// Active ancestor trail length at checkpoint.
    anc_trails_len: usize,
    /// Used field trie nodes length at checkpoint.
    used_field_tries_len: usize,
    /// Open frame stack length at checkpoint.
    open_frames_len: usize,
    /// Whether any `StreamExists` edge was absorbed before checkpoint.
    has_stream_exists: Flag,
    /// Whether any `ProbeExists` edge was absorbed before checkpoint.
    has_probe_exists: Flag,
}

/// Classification outcome for one `(cid, path_head)` entry at a trie leaf.
enum LeafMatchOutcome {
    /// Clause runs standard `matcher::match_root` from `pc = 0`.
    Matcher,
    /// Clause is 100% DAG-proven and emits directly into `HitSlab`.
    Direct {
        /// Direct-emit slot-binding plan.
        plan: DirectPlan,
        /// Arena indices of `TrieNode::Field` nodes that must stream multi-valued children.
        stream_fields: Vec<u32>,
    },
    /// Clause skips `0..spec.resume_pc` and resumes in `matcher` with pre-seeded registers.
    Resume {
        /// Prefix handoff specification.
        spec: DagResumeSpec,
        /// Arena indices of `TrieNode::Field` nodes that must stream multi-valued children.
        stream_fields: Vec<u32>,
    },
}

/// Single step transition while matching a clause VM prefix against a DAG path.
#[derive(Clone, Copy)]
enum PrefixStep {
    /// Consumed the current instruction and advanced `pc`.
    Continue,
    /// Reached a non-prefix instruction; stop scanning.
    Stop,
}

/// Mutable state walking a clause's VM prefix against one DAG leaf path.
struct PrefixScan {
    /// Current instruction pointer.
    pc: usize,
    /// Active register-to-`DagTrail` index table.
    reg_to_trail: [u8; MAX_VM_REGS],
    /// Whole-node captures absorbed along the prefix.
    pre_captures: Vec<DirectSlotBind>,
    /// Open `extra_ancestors` trail indices accumulated along the prefix.
    anc_trails: Vec<u8>,
    /// `TrieNode::Field` arena indices consumed along the prefix.
    used_field_tries: Vec<u32>,
    /// Stack of open `FieldNode`/`FieldNodeMulti` sub-blocks.
    open_frames: Vec<OpenPrefixFrame>,
    /// Speculative checkpoints rolled back if their frame never closes cleanly.
    rollback_stack: Vec<PrefixCheckpoint>,
    /// Raised iff at least one `StreamExists` edge was absorbed.
    has_stream_exists: Flag,
    /// Raised iff at least one `ProbeExists` edge was absorbed.
    has_probe_exists: Flag,
    /// Raised iff `VmOp::Emit` was reached with zero open frames.
    reached_emit: Flag,
    /// Raised iff whole-node captures can be materialized inline.
    can_capture_inline: Flag,
}

impl PrefixScan {
    /// Initialize a prefix scan rooted at `reg 0 -> trail 0`.
    fn new(can_capture_inline: Flag) -> Self {
        let mut reg_to_trail = [u8::MAX; MAX_VM_REGS];
        reg_to_trail[0] = 0;
        Self {
            pc: 0,
            reg_to_trail,
            pre_captures: Vec::new(),
            anc_trails: Vec::new(),
            used_field_tries: Vec::new(),
            open_frames: Vec::new(),
            rollback_stack: Vec::new(),
            has_stream_exists: Flag::Lowered,
            has_probe_exists: Flag::Lowered,
            reached_emit: Flag::Lowered,
            can_capture_inline,
        }
    }

    /// Consume a `FieldNode` or `FieldNodeMulti` instruction when proven by `steps`.
    fn step_field_op(
        &mut self,
        ops: &[VmOp],
        op_map: &VmOpMap,
        steps: &[DagPathNode],
        op: &VmOp,
    ) -> PrefixStep {
        let FieldOpMatch::Field(fv) = unpack_field_op(op) else {
            return PrefixStep::Stop;
        };
        if !matches!(fv.exec, AxisExec::StreamExists | AxisExec::ProbeExists) || fv.sub_len < 2 {
            return PrefixStep::Stop;
        }
        let Some(&src_trail) = self.reg_to_trail.get(usize::from(fv.src)) else {
            return PrefixStep::Stop;
        };
        if src_trail == u8::MAX || usize::from(fv.dst) >= MAX_VM_REGS {
            return PrefixStep::Stop;
        }
        let OpEdgeLookup::Found(edge_id) = lookup_op_edge(&op_map.field_edges, self.pc) else {
            return PrefixStep::Stop;
        };
        let FieldStepLookup::Found {
            trail_idx: dst_trail,
            trie_node_idx,
        } = find_field_edge_before_barrier(steps, src_trail, fv, edge_id)
        else {
            return PrefixStep::Stop;
        };
        let end_pc = self.pc + usize::from(fv.sub_len) - 1;
        if !matches!(ops.get(end_pc), Some(VmOp::EndSub)) {
            return PrefixStep::Stop;
        }
        let needs_close_for_anc =
            fv.anc == AncScope::Track && rest_only_end_or_emit(ops, end_pc + 1) == Flag::Lowered;
        let needs_close_for_probe =
            fv.exec == AxisExec::ProbeExists && self.has_stream_exists == Flag::Raised;
        if needs_close_for_anc || needs_close_for_probe {
            self.rollback_stack.push(PrefixCheckpoint {
                pc: self.pc,
                reg_to_trail: self.reg_to_trail,
                pre_captures_len: self.pre_captures.len(),
                anc_trails_len: self.anc_trails.len(),
                used_field_tries_len: self.used_field_tries.len(),
                open_frames_len: self.open_frames.len(),
                has_stream_exists: self.has_stream_exists,
                has_probe_exists: self.has_probe_exists,
            });
        }
        if let Some(dst_slot) = self.reg_to_trail.get_mut(usize::from(fv.dst)) {
            *dst_slot = dst_trail;
        }
        let pushed_anc = if fv.anc == AncScope::Track {
            self.anc_trails.push(src_trail);
            Flag::Raised
        } else {
            Flag::Lowered
        };
        if fv.exec == AxisExec::StreamExists {
            self.has_stream_exists = Flag::Raised;
        } else {
            self.has_probe_exists = Flag::Raised;
        }
        self.used_field_tries.push(trie_node_idx);
        self.open_frames
            .push(OpenPrefixFrame { end_pc, pushed_anc });
        self.pc += 1;
        PrefixStep::Continue
    }

    /// Advance one VM opcode against `steps`.
    fn step_op(
        &mut self,
        ops: &[VmOp],
        op_map: &VmOpMap,
        steps: &[DagPathNode],
        op: &VmOp,
    ) -> PrefixStep {
        match op {
            VmOp::CaptureWhole { reg, slot } => {
                if self.can_capture_inline == Flag::Lowered {
                    return PrefixStep::Stop;
                }
                let Some(&trail_idx) = self.reg_to_trail.get(usize::from(*reg)) else {
                    return PrefixStep::Stop;
                };
                let Ok(slot_u16) = u16::try_from(slot.0) else {
                    return PrefixStep::Stop;
                };
                if trail_idx == u8::MAX {
                    return PrefixStep::Stop;
                }
                self.pre_captures.push(DirectSlotBind {
                    slot: slot_u16,
                    trail_idx,
                });
                self.pc += 1;
                PrefixStep::Continue
            }
            VmOp::FieldNode { .. } | VmOp::FieldNodeMulti(_) => {
                self.step_field_op(ops, op_map, steps, op)
            }
            VmOp::EndSub => {
                let Some(top) = self.open_frames.last().copied() else {
                    return PrefixStep::Stop;
                };
                if top.end_pc != self.pc || self.open_frames.pop().is_none() {
                    return PrefixStep::Stop;
                }
                if top.pushed_anc == Flag::Raised && self.anc_trails.pop().is_none() {
                    return PrefixStep::Stop;
                }
                if let Some(cp) = self.rollback_stack.last()
                    && cp.open_frames_len == self.open_frames.len()
                    && self.rollback_stack.pop().is_none()
                {
                    return PrefixStep::Stop;
                }
                self.pc += 1;
                PrefixStep::Continue
            }
            VmOp::Emit => {
                if self.open_frames.is_empty() && self.rollback_stack.is_empty() {
                    self.reached_emit = Flag::Raised;
                }
                PrefixStep::Stop
            }
            VmOp::CheckTag { .. }
            | VmOp::CheckOp { .. }
            | VmOp::CheckSource { .. }
            | VmOp::CheckFactNum { .. }
            | VmOp::CheckFactBytes { .. }
            | VmOp::CheckFact { .. } => {
                if local_op_is_proven(ops, op_map, steps, &self.reg_to_trail, self.pc, op)
                    == Flag::Raised
                {
                    self.pc += 1;
                    PrefixStep::Continue
                } else {
                    PrefixStep::Stop
                }
            }
            VmOp::ParentNode { .. }
            | VmOp::ParentNodeMulti(_)
            | VmOp::NearestNode(_)
            | VmOp::AncestorNode(_)
            | VmOp::SemanticEdge(_)
            | VmOp::CapturePattern { .. }
            | VmOp::CheckPrefix { .. }
            | VmOp::ExcludePrefix { .. }
            | VmOp::CheckFactOr { .. }
            | VmOp::CheckFieldIndex { .. }
            | VmOp::CheckLine { .. }
            | VmOp::CheckRegex { .. }
            | VmOp::CheckJoin { .. }
            | VmOp::CheckTupleSet(_)
            | VmOp::ChildAxis(_)
            | VmOp::DescendantAxis(_)
            | VmOp::SiblingAxis(_) => PrefixStep::Stop,
        }
    }

    /// Roll back to the earliest unclosed checkpoint and finalize into `Direct`, `Resume`, or `Matcher`.
    fn finalize(mut self, ops: &[VmOp]) -> LeafMatchOutcome {
        if let Some(cp) = self.rollback_stack.first() {
            self.pc = cp.pc;
            self.reg_to_trail = cp.reg_to_trail;
            self.pre_captures.truncate(cp.pre_captures_len);
            self.anc_trails.truncate(cp.anc_trails_len);
            self.used_field_tries.truncate(cp.used_field_tries_len);
            self.has_stream_exists = cp.has_stream_exists;
            self.has_probe_exists = cp.has_probe_exists;
            self.reached_emit = Flag::Lowered;
        }
        if self.reached_emit == Flag::Raised && self.can_capture_inline == Flag::Raised {
            let captures_child = if self.pre_captures.iter().any(|bind| bind.trail_idx > 0) {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            let stream_fields = if captures_child == Flag::Raised {
                self.used_field_tries
            } else {
                Vec::new()
            };
            return LeafMatchOutcome::Direct {
                plan: DirectPlan {
                    binds: self.pre_captures.into_boxed_slice(),
                    captures_child,
                },
                stream_fields,
            };
        }
        self.build_resume_outcome(ops)
    }

    /// Lower a partial proven prefix into a `LeafMatchOutcome::Resume` spec when `pc > 0`.
    fn build_resume_outcome(self, ops: &[VmOp]) -> LeafMatchOutcome {
        if self.pc == 0 || self.used_field_tries.is_empty() {
            return LeafMatchOutcome::Matcher;
        }
        let Ok(resume_pc) = u16::try_from(self.pc) else {
            return LeafMatchOutcome::Matcher;
        };
        let live_mask = collect_live_in_regs(ops.get(self.pc..).unwrap_or(&[]));
        let mut trail_indices: Vec<u8> = Vec::with_capacity(MAX_DAG_RESUME_NODES);
        let mut regs: Vec<DagRegBind> = Vec::new();
        for reg_idx in 0..MAX_VM_REGS {
            let Ok(reg_u8) = u8::try_from(reg_idx) else {
                return LeafMatchOutcome::Matcher;
            };
            if (live_mask & (1_u32 << u32::from(reg_u8))) == 0 {
                continue;
            }
            let Some(&trail_idx) = self.reg_to_trail.get(reg_idx) else {
                return LeafMatchOutcome::Matcher;
            };
            if trail_idx == u8::MAX {
                return LeafMatchOutcome::Matcher;
            }
            let InternedTrail::At(node_idx) = intern_resume_trail(&mut trail_indices, trail_idx)
            else {
                return LeafMatchOutcome::Matcher;
            };
            regs.push(DagRegBind {
                reg: reg_u8,
                node_idx,
            });
        }
        let mut slots: Vec<DagSlotBind> = Vec::with_capacity(self.pre_captures.len());
        for bind in &self.pre_captures {
            let InternedTrail::At(node_idx) =
                intern_resume_trail(&mut trail_indices, bind.trail_idx)
            else {
                return LeafMatchOutcome::Matcher;
            };
            slots.push(DagSlotBind {
                slot: bind.slot,
                node_idx,
            });
        }
        let mut extra_anc_nodes: Vec<u8> = Vec::with_capacity(self.anc_trails.len());
        for &trail_idx in &self.anc_trails {
            let InternedTrail::At(node_idx) = intern_resume_trail(&mut trail_indices, trail_idx)
            else {
                return LeafMatchOutcome::Matcher;
            };
            extra_anc_nodes.push(node_idx);
        }
        let probe_once =
            if self.has_probe_exists == Flag::Raised && self.has_stream_exists == Flag::Lowered {
                Flag::Raised
            } else {
                Flag::Lowered
            };
        LeafMatchOutcome::Resume {
            spec: DagResumeSpec {
                resume_pc,
                trail_indices: trail_indices.into_boxed_slice(),
                regs: regs.into_boxed_slice(),
                slots: slots.into_boxed_slice(),
                extra_anc_nodes: extra_anc_nodes.into_boxed_slice(),
                probe_once,
                streams_child: Flag::Raised,
            },
            stream_fields: self.used_field_tries,
        }
    }
}

/// Match `clause.vm` against one leaf's DAG `steps` to produce `Direct`, `Resume`, or `Matcher`.
fn classify_leaf_entry(
    clause: &CompiledClause,
    op_map: &VmOpMap,
    steps: &[DagPathNode],
) -> LeafMatchOutcome {
    if !matches!(clause.token_root, TokenRootPresence::NodeOnly) {
        return LeafMatchOutcome::Matcher;
    }
    let ops = clause.vm.ops.as_ref();
    let can_capture_inline =
        if clause.uses_index == Flag::Lowered && clause.anc_count_queries.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    let mut scan = PrefixScan::new(can_capture_inline);
    while let Some(op) = ops.get(scan.pc) {
        if matches!(scan.step_op(ops, op_map, steps, op), PrefixStep::Stop) {
            break;
        }
    }
    scan.finalize(ops)
}

/// Deduplicating interner for `DirectPlan` and `DagResumeSpec` tables.
struct DagTableInterner {
    /// Interned `DirectPlan` table.
    direct_plans: Vec<DirectPlan>,
    /// Lookup map for `DirectPlan` deduplication.
    direct_map: FxHashMap<DirectPlan, u16>,
    /// Interned `DagResumeSpec` table.
    resume_specs: Vec<DagResumeSpec>,
    /// Lookup map for `DagResumeSpec` deduplication.
    resume_map: FxHashMap<DagResumeSpec, u16>,
}

impl DagTableInterner {
    /// Create empty interners.
    fn new() -> Self {
        Self {
            direct_plans: Vec::new(),
            direct_map: FxHashMap::default(),
            resume_specs: Vec::new(),
            resume_map: FxHashMap::default(),
        }
    }

    /// Intern `plan`, returning [`DIRECT_PLAN_ROOT_SLOT0`] for the root-only slot-0 fast path.
    fn intern_direct(&mut self, plan: DirectPlan) -> InternedId {
        if plan.captures_child == Flag::Lowered
            && matches!(
                plan.binds.as_ref(),
                [DirectSlotBind {
                    slot: 0,
                    trail_idx: 0
                }]
            )
        {
            return InternedId::Id(DIRECT_PLAN_ROOT_SLOT0);
        }
        if let Some(&id) = self.direct_map.get(&plan) {
            return InternedId::Id(id);
        }
        let Ok(id) = u16::try_from(self.direct_plans.len()) else {
            return InternedId::Full;
        };
        if id == DIRECT_PLAN_ROOT_SLOT0 || self.direct_map.insert(plan.clone(), id).is_some() {
            return InternedId::Full;
        }
        self.direct_plans.push(plan);
        InternedId::Id(id)
    }

    /// Intern `spec` into `self.resume_specs`.
    fn intern_resume(&mut self, spec: DagResumeSpec) -> InternedId {
        if let Some(&id) = self.resume_map.get(&spec) {
            return InternedId::Id(id);
        }
        let Ok(id) = u16::try_from(self.resume_specs.len()) else {
            return InternedId::Full;
        };
        if self.resume_map.insert(spec.clone(), id).is_some() {
            return InternedId::Full;
        }
        self.resume_specs.push(spec);
        InternedId::Id(id)
    }
}

/// Apply sorted `overrides` onto one arena leaf node (upgrading `SingleLeaf` or attaching `Leaf` slice).
fn apply_leaf_overrides(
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
                // SingleLeaf override list was unexpectedly empty.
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
        | TrieNode::NameTests { .. }
        | TrieNode::ChildKind { .. }
        | TrieNode::Parent { .. }
        | TrieNode::ResetToRoot { .. } => {}
    }
}

/// Patch all trie leaves in `built.arena` into `DirectLeaf` / `ResumeLeaf` / `MultiLeafData` overrides
/// and mark `TrieNode::Field::stream_children` wherever multi-child streaming is required.
pub(super) fn patch_dag_leaves(
    built: &mut BuiltTries,
    clauses: &[CompiledClause],
    fast_gates: &[ClauseFastGate],
    op_maps: &[VmOpMap],
) -> PatchedDagTables {
    let mut interner = DagTableInterner::new();
    let mut path_buf: Vec<DagPathNode> = Vec::with_capacity(32);
    let mut stream_field_nodes: Vec<u32> = Vec::new();
    let mut leaf_overrides: Vec<(u16, LeafOverride)> = Vec::new();
    let leaf_paths = std::mem::take(&mut built.leaf_paths);

    for record in &leaf_paths {
        let Ok(arena_idx) = usize::try_from(record.leaf_id.0) else {
            continue;
        };
        let mut overrides: Vec<(u16, LeafOverride)> = Vec::new();
        for &(cid, path_head) in &record.entries {
            let cidx = usize::from(cid);
            let (Some(clause), Some(op_map)) = (clauses.get(cidx), op_maps.get(cidx)) else {
                continue;
            };
            reconstruct_path(&built.path_pool, path_head, &mut path_buf);
            match classify_leaf_entry(clause, op_map, &path_buf) {
                LeafMatchOutcome::Matcher => {}
                LeafMatchOutcome::Direct {
                    plan,
                    stream_fields,
                } => {
                    if let InternedId::Id(plan_id) = interner.intern_direct(plan) {
                        overrides.push((cid, LeafOverride::Direct(plan_id)));
                        stream_field_nodes.extend(stream_fields);
                    }
                }
                LeafMatchOutcome::Resume {
                    spec,
                    stream_fields,
                } => {
                    if let InternedId::Id(spec_id) = interner.intern_resume(spec) {
                        overrides.push((cid, LeafOverride::Resume(spec_id)));
                        stream_field_nodes.extend(stream_fields);
                    }
                }
            }
        }
        if !overrides.is_empty()
            && let Some(node) = built.arena.get_mut(arena_idx)
        {
            apply_leaf_overrides(node, fast_gates, &mut overrides, &mut leaf_overrides);
        }
    }

    for field_idx in stream_field_nodes {
        if let Ok(idx) = usize::try_from(field_idx)
            && let Some(TrieNode::Field {
                stream_children, ..
            }) = built.arena.get_mut(idx)
        {
            *stream_children = Flag::Raised;
        }
    }

    PatchedDagTables {
        direct_plans: interner.direct_plans.into_boxed_slice(),
        resume_specs: interner.resume_specs.into_boxed_slice(),
        leaf_overrides: leaf_overrides.into_boxed_slice(),
    }
}

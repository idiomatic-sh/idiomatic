//! Flat register bytecode VM compiler lowering `CompiledShape` / `VmTail` into compact `VmProgram`.

use super::super::constants::VM_INIT_CAP;
use super::super::types::{ExportCaps, VmBuilder, VmReg, VmRootStep};
use super::vm_edge::{EmitEdgeCtx, VmEdgeEmitter};
use super::{classify, vm_analysis};
use crate::direct_match::concepts::vm_ir::ops::{
    OpCheckData, RegexCheckData, SourceCheckData, VmOp, VmProgram, VmTupleSetCheck,
};
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, CapturePattern, CompiledFactTest, CompiledRegex, LineExact, OpSpellingFilter,
    SlotTarget,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{CompiledShape, MAX_VM_REGS, MAX_VM_SLOTS};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{CaptureMode, EdgeKey, MatchElement};
use std::collections::BTreeSet;
use std::mem;

/// Context for emitting a single shape into a `VmBuilder`.
#[derive(Clone, Copy)]
pub(super) struct EmitShapeCtx {
    /// Target register holding the matched node or token.
    pub(super) reg: VmReg,
    /// Next free VM register index available for child axes.
    pub(super) next_reg: VmReg,
    /// Whether this shape is the clause root or a nested edge target.
    pub(super) step: VmRootStep,
    /// Whether captures in this shape are exported or probed only.
    pub(super) export_caps: ExportCaps,
    /// Number of capture slots allocated before entering this shape.
    pub(super) slots_so_far: Count,
    /// Pre-bound whole-node root capture slot (for `ResumeLeaf` `PriorExtreme` preservation).
    pub(super) prebound_anchor: SlotTarget,
}

/// Resolve the capture slot in the context of this shape and its parent.
fn bound_slot(ctx: EmitShapeCtx, shape: &CompiledShape) -> SlotTarget {
    if ctx.export_caps == ExportCaps::Export {
        match shape.capture {
            CaptureMode::Project => SlotTarget::Slot(Count(0)),
            CaptureMode::Operand(slot_idx) | CaptureMode::KeyOnly(slot_idx) => {
                SlotTarget::Slot(slot_idx)
            }
            CaptureMode::Local => SlotTarget::Absent,
        }
    } else {
        SlotTarget::Absent
    }
}

/// Compilation inputs shared across the root shape lowering pass.
pub(super) struct VmCompileConfig {
    /// Whether every axis must track ancestor pointers.
    pub(super) track_anc_all: Flag,
    /// Bitmask of capture slots whose owner node is referenced by conditions.
    pub(super) owner_dep_slots: u64,
    /// Language node-kind mask used to identify node-only targets.
    pub(super) node_kinds: KindMask,
    /// Capture slots read outside their binding edge.
    pub(super) live_slots: BTreeSet<Count>,
}

impl VmBuilder {
    /// Emits local checks, capture instructions, and child edges for `shape`, returning updated `next_reg`.
    pub(super) fn emit_shape(
        &mut self,
        shape: &mut CompiledShape,
        ctx: EmitShapeCtx,
    ) -> Result<VmReg, DirectCompileError> {
        if usize::from(ctx.reg.0) >= MAX_VM_REGS {
            return Err(DirectCompileError::InvalidCapture);
        }
        self.emit_local_checks(shape, ctx.reg);
        self.emit_regex_checks(shape, ctx.reg, ctx.step);
        self.emit_fact_and_join_checks(shape, ctx.reg)?;

        let mut next_reg = ctx.next_reg;
        let mut next_slots = ctx.slots_so_far;
        let bound_slot = bound_slot(ctx, shape);
        let has_cap_pattern = !matches!(shape.capture_pattern, CapturePattern::Whole);
        let first_cap_dep = shape
            .edges
            .iter()
            .position(|edge| {
                !matches!(edge.key, EdgeKey::Unkeyed)
                    || edge.row_independent == Flag::Lowered
                    || (classify::bind_seal(edge.seal) == Flag::Raised
                        && edge.target.has_captures == Flag::Raised)
            })
            .unwrap_or(shape.edges.len());

        let (pre_edges, post_edges) = shape.edges.split_at_mut(first_cap_dep);
        for edge in pre_edges {
            let out = VmEdgeEmitter(self).emit_edge(
                edge,
                EmitEdgeCtx {
                    anchor: SlotTarget::Absent,
                    src: ctx.reg,
                    next_reg,
                    export_caps: ctx.export_caps,
                    slots_so_far: next_slots,
                },
            )?;
            next_reg = out.next_reg;
            next_slots = out.slots_so_far;
        }

        if matches!(bound_slot, SlotTarget::Slot(_)) || has_cap_pattern {
            if matches!(bound_slot, SlotTarget::Slot(_)) {
                next_slots.0 += 1;
                if next_slots.0 > MAX_VM_SLOTS {
                    return Err(DirectCompileError::InvalidCapture);
                }
                self.max_slots = Count(self.max_slots.0.max(next_slots.0));
            }
            let cap_pattern = mem::replace(&mut shape.capture_pattern, CapturePattern::Whole);
            if let SlotTarget::Slot(slot) = bound_slot
                && matches!(cap_pattern, CapturePattern::Whole)
            {
                self.ops.push(VmOp::CaptureWhole {
                    reg: ctx.reg.0,
                    slot,
                });
            } else {
                self.ops.push(VmOp::CapturePattern {
                    reg: ctx.reg.0,
                    slot: bound_slot,
                    pattern: Box::new(cap_pattern),
                });
            }
        }

        let effective_anchor = if matches!(bound_slot, SlotTarget::Slot(_)) {
            bound_slot
        } else {
            ctx.prebound_anchor
        };
        for edge in post_edges {
            let out = VmEdgeEmitter(self).emit_edge(
                edge,
                EmitEdgeCtx {
                    anchor: if has_cap_pattern
                        || shape.element != MatchElement::Node
                        || ctx.step != VmRootStep::Root
                    {
                        SlotTarget::Absent
                    } else {
                        effective_anchor
                    },
                    src: ctx.reg,
                    next_reg,
                    export_caps: ctx.export_caps,
                    slots_so_far: next_slots,
                },
            )?;
            next_reg = out.next_reg;
            next_slots = out.slots_so_far;
        }
        Ok(next_reg)
    }

    /// Emits `CaptureWhole` / `CapturePattern` for `shape` if bound, returning updated `slots_so_far`.
    pub(super) fn emit_shape_capture(
        &mut self,
        shape: &mut CompiledShape,
        reg: VmReg,
        bound_slot: SlotTarget,
        mut slots_so_far: Count,
    ) -> Result<Count, DirectCompileError> {
        let has_cap_pattern = !matches!(shape.capture_pattern, CapturePattern::Whole);
        if matches!(bound_slot, SlotTarget::Slot(_)) || has_cap_pattern {
            if matches!(bound_slot, SlotTarget::Slot(_)) {
                slots_so_far.0 += 1;
                if slots_so_far.0 > MAX_VM_SLOTS {
                    return Err(DirectCompileError::InvalidCapture);
                }
                self.max_slots = Count(self.max_slots.0.max(slots_so_far.0));
            }
            let cap_pattern = mem::replace(&mut shape.capture_pattern, CapturePattern::Whole);
            if let SlotTarget::Slot(slot) = bound_slot
                && matches!(cap_pattern, CapturePattern::Whole)
            {
                self.ops.push(VmOp::CaptureWhole { reg: reg.0, slot });
            } else {
                self.ops.push(VmOp::CapturePattern {
                    reg: reg.0,
                    slot: bound_slot,
                    pattern: Box::new(cap_pattern),
                });
            }
        }
        Ok(slots_so_far)
    }

    /// Emits local field-index, tag, operator, source, and line checks for `shape`.
    pub(super) fn emit_local_checks(&mut self, shape: &mut CompiledShape, reg: VmReg) {
        let reg_u8 = reg.0;
        for &test in &shape.field_index_tests {
            self.ops.push(VmOp::CheckFieldIndex { reg: reg_u8, test });
        }
        if !shape.tags.is_empty() {
            self.ops.push(VmOp::CheckTag {
                reg: reg_u8,
                tags: mem::take(&mut shape.tags),
            });
        }
        let op_allow = mem::replace(&mut shape.op_spellings, OpSpellingFilter::Any);
        if !matches!(op_allow, OpSpellingFilter::Any) || !shape.exclude_op_spellings.is_empty() {
            self.ops.push(VmOp::CheckOp {
                reg: reg_u8,
                data: Box::new(OpCheckData {
                    allow: op_allow,
                    exclude: mem::take(&mut shape.exclude_op_spellings),
                }),
            });
        }
        let src_allow = mem::take(&mut shape.source_one_of);
        if !src_allow.is_empty() || !shape.exclude_source_one_of.is_empty() {
            self.ops.push(VmOp::CheckSource {
                reg: reg_u8,
                data: Box::new(SourceCheckData {
                    allow: src_allow,
                    exclude: mem::take(&mut shape.exclude_source_one_of),
                }),
            });
        }
        if shape.line_head == Flag::Raised || !matches!(shape.line_exact, LineExact::Any) {
            self.ops.push(VmOp::CheckLine {
                reg: reg_u8,
                line_head: if shape.line_head == Flag::Raised {
                    AncScope::Track
                } else {
                    AncScope::None
                },
                exact: shape.line_exact,
            });
        }
    }

    /// Emits prefix fast-path checks and remaining regex checks for `shape`.
    pub(super) fn emit_regex_checks(
        &mut self,
        shape: &mut CompiledShape,
        reg: VmReg,
        step: VmRootStep,
    ) {
        let reg_u8 = reg.0;
        let raw_matches = mem::take(&mut shape.matches);
        let mut rem_matches = Vec::with_capacity(raw_matches.len());
        for re in raw_matches {
            if let CompiledRegex::StartsWith(prefix) = re {
                self.ops.push(VmOp::CheckPrefix {
                    reg: reg_u8,
                    prefix,
                });
            } else {
                rem_matches.push(re);
            }
        }
        let raw_excludes = mem::take(&mut shape.excludes);
        let mut rem_excludes = Vec::with_capacity(raw_excludes.len());
        for re in raw_excludes {
            if let CompiledRegex::StartsWith(prefix) = re {
                self.ops.push(VmOp::ExcludePrefix {
                    reg: reg_u8,
                    prefix,
                });
            } else {
                rem_excludes.push(re);
            }
        }
        if !rem_matches.is_empty() || !rem_excludes.is_empty() {
            let needles = if step == VmRootStep::Nested {
                mem::take(&mut shape.required_needles)
            } else {
                shape.required_needles.iter().cloned().collect()
            };
            self.ops.push(VmOp::CheckRegex {
                reg: reg_u8,
                data: Box::new(RegexCheckData {
                    needles,
                    matches: rem_matches.into_boxed_slice(),
                    excludes: rem_excludes.into_boxed_slice(),
                }),
            });
        }
    }

    /// Emits cost-ordered fact checks, fact-OR groups, and join checks for `shape`.
    pub(super) fn emit_fact_and_join_checks(
        &mut self,
        shape: &mut CompiledShape,
        reg: VmReg,
    ) -> Result<(), DirectCompileError> {
        let reg_u8 = reg.0;
        let mut pending_facts: Vec<(usize, CompiledFactTest)> = mem::take(&mut shape.fact_tests)
            .into_iter()
            .enumerate()
            .collect();
        pending_facts
            .sort_unstable_by_key(|(idx, fact)| (vm_analysis::fact_cost_rank(fact.property), *idx));
        for (_, ft) in pending_facts {
            self.ops.push(VmOp::CheckFact {
                reg: reg_u8,
                test: Box::new(ft),
            });
        }
        for group in mem::take(&mut shape.fact_or_tests) {
            self.ops.push(VmOp::CheckFactOr {
                reg: reg_u8,
                tests: group,
            });
        }

        let base_idx = self.joins.len();
        self.joins.extend(mem::take(&mut shape.join_tests));
        for idx in base_idx..self.joins.len() {
            let join_idx = u16::try_from(idx)
                .ok()
                .ok_or(DirectCompileError::InvalidCapture)?;
            self.ops.push(VmOp::CheckJoin {
                self_reg: reg_u8,
                join_idx,
            });
        }
        Ok(())
    }
}

/// Construct an initialized [`VmBuilder`] for direct single-IR `VmTail` emission.
pub(super) fn new_vm_builder(config: VmCompileConfig) -> VmBuilder {
    VmBuilder {
        ops: Vec::with_capacity(VM_INIT_CAP),
        joins: Vec::new(),
        needles: Vec::new(),
        max_slots: Count(0),
        track_anc_all: config.track_anc_all,
        owner_dep_slots: config.owner_dep_slots,
        node_kinds: config.node_kinds,
        live_slots: config.live_slots,
    }
}

/// Append trailing tuple-set checks and terminal `VmOp::Emit`, finalizing a [`VmProgram`].
pub(super) fn finish_vm_builder(
    mut builder: VmBuilder,
    tuple_checks: Vec<VmTupleSetCheck>,
) -> Result<VmProgram, DirectCompileError> {
    for tc in tuple_checks {
        builder.ops.push(VmOp::CheckTupleSet(Box::new(tc)));
    }
    builder.ops.push(VmOp::Emit);
    if builder.ops.len() > usize::from(u16::MAX) {
        return Err(DirectCompileError::VmCapacityExceeded);
    }
    Ok(VmProgram {
        ops: builder.ops.into_boxed_slice(),
        joins: builder.joins.into_boxed_slice(),
        needles: builder.needles.into_boxed_slice(),
    })
}

/// Compiles a standalone `CompiledShape` and trailing tuple-set checks into a `VmProgram`.
pub(super) fn compile_vm(
    root: &mut CompiledShape,
    config: VmCompileConfig,
    tuple_checks: Vec<VmTupleSetCheck>,
) -> Result<VmProgram, DirectCompileError> {
    let mut builder = new_vm_builder(config);
    let root_ctx = EmitShapeCtx {
        reg: VmReg(0),
        next_reg: VmReg(1),
        step: VmRootStep::Root,
        export_caps: ExportCaps::Export,
        slots_so_far: Count(0),
        prebound_anchor: SlotTarget::Absent,
    };
    let final_reg = builder.emit_shape(root, root_ctx)?;
    if usize::from(final_reg.0) > MAX_VM_REGS {
        return Err(DirectCompileError::InvalidCapture);
    }
    finish_vm_builder(builder, tuple_checks)
}

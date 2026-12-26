//! Flat register bytecode VM compiler lowering `CompiledShape` into compact `VmProgram`.

use super::super::constants::{
    PROVEN_BINDING_ACCESS, PROVEN_BINDING_KIND, PROVEN_BINDING_STATE, PROVEN_QUALIFIED_NAME,
    PROVEN_STATIC_NAME, VM_INIT_CAP,
};
use super::super::types::{ExportCaps, ProvenEdges, ProvenFacts, VmBuilder, VmReg, VmRootStep};
use super::{classify, vm_analysis};
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, CapturePattern, CompiledFactConst, CompiledRegex, LineExact, OpCheckData,
    OpSpellingFilter, RegexCheckData, SlotTarget, SourceCheckData, VmOp, VmProgram,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{CompiledEdge, CompiledShape, MAX_VM_REGS, MAX_VM_SLOTS};
use ryo_language::{Count, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, MatchElement, Navigation, Seal,
};

const fn fact_proven_bit(prop: SyntaxProperty) -> ProvenFacts {
    ProvenFacts(match prop {
        SyntaxProperty::StaticName => PROVEN_STATIC_NAME,
        SyntaxProperty::QualifiedName => PROVEN_QUALIFIED_NAME,
        SyntaxProperty::BindingState => PROVEN_BINDING_STATE,
        SyntaxProperty::BindingAccess => PROVEN_BINDING_ACCESS,
        SyntaxProperty::BindingKind => PROVEN_BINDING_KIND,
        _ => 0,
    })
}

impl VmBuilder {
    pub(super) fn emit_shape(
        &mut self,
        shape: &CompiledShape,
        reg: VmReg,
        next_reg: &mut VmReg,
        step: VmRootStep,
        export_caps: ExportCaps,
        slots_so_far: Count,
        strip_parent: Flag,
        proven_facts: ProvenFacts,
        proven_edges: ProvenEdges,
    ) -> Result<(), DirectCompileError> {
        if usize::from(reg.0) >= MAX_VM_REGS {
            return Err(DirectCompileError::InvalidCapture);
        }
        self.emit_local_checks(shape, reg, step, proven_facts)?;

        let is_proven_edge = |idx: Count, e: &CompiledEdge| {
            if step == VmRootStep::Root && idx.0 < 64 && (proven_edges.0 & (1_u64 << idx.0)) != 0 {
                return true;
            }
            strip_parent == Flag::Raised
                && step == VmRootStep::Root
                && e.navigation == Navigation::Parent
                && matches!(e.through, EdgePath::Direct)
                && matches!(e.seal, Seal::Exists | Seal::First | Seal::Last)
                && matches!(e.target.element, MatchElement::Node | MatchElement::Element)
                && !e.target.kinds.is_empty()
                && e.target.has_captures == Flag::Lowered
                && classify::shape_has_no_local_tests(&e.target) == Flag::Raised
                && e.target.edges.is_empty()
        };

        let mut next_slots = slots_so_far;
        let bound_slot = if export_caps == ExportCaps::Export {
            match shape.capture {
                CaptureMode::Project => SlotTarget::Slot(Count(0)),
                CaptureMode::Operand(c) => SlotTarget::Slot(c),
                CaptureMode::Local => SlotTarget::Absent,
            }
        } else {
            SlotTarget::Absent
        };
        let has_cap_pattern = !matches!(shape.capture_pattern, CapturePattern::Whole);
        let first_cap_dep = shape
            .edges
            .iter()
            .position(|e| {
                !matches!(e.key, EdgeKey::Unkeyed)
                    || e.row_independent == Flag::Lowered
                    || (classify::bind_seal(e.seal) == Flag::Raised
                        && e.target.has_captures == Flag::Raised)
            })
            .unwrap_or(shape.edges.len());

        for (idx, e) in shape.edges[..first_cap_dep].iter().enumerate() {
            if is_proven_edge(Count(idx), e) {
                continue;
            }
            self.emit_edge(e, reg, next_reg, export_caps, &mut next_slots)?;
        }

        if matches!(bound_slot, SlotTarget::Slot(_)) || has_cap_pattern {
            if matches!(bound_slot, SlotTarget::Slot(_)) {
                next_slots.0 += 1;
                if next_slots.0 > MAX_VM_SLOTS {
                    return Err(DirectCompileError::InvalidCapture);
                }
                self.max_slots = Count(self.max_slots.0.max(next_slots.0));
            }
            if let SlotTarget::Slot(sl) = bound_slot
                && matches!(shape.capture_pattern, CapturePattern::Whole)
            {
                self.ops.push(VmOp::CaptureWhole {
                    reg: reg.0,
                    slot: sl,
                });
            } else {
                self.ops.push(VmOp::CapturePattern {
                    reg: reg.0,
                    slot: bound_slot,
                    pattern: Box::new(shape.capture_pattern.clone()),
                });
            }
        }

        for (off, e) in shape.edges[first_cap_dep..].iter().enumerate() {
            if is_proven_edge(Count(first_cap_dep + off), e) {
                continue;
            }
            self.emit_edge(e, reg, next_reg, export_caps, &mut next_slots)?;
        }
        Ok(())
    }

    fn emit_local_checks(
        &mut self,
        shape: &CompiledShape,
        reg: VmReg,
        step: VmRootStep,
        proven_facts: ProvenFacts,
    ) -> Result<(), DirectCompileError> {
        let reg_u8 = reg.0;
        let trie_proven = step == VmRootStep::Root && shape.element == MatchElement::Node;
        let strip_tag = trie_proven && shape.tags.len() == 1;
        let strip_op = trie_proven
            && matches!(
                &shape.op_spellings,
                OpSpellingFilter::OneOf(set) if !set.is_empty() && set.len() <= 8
            );
        let strip_source = trie_proven
            && shape.source_one_of.len() == 1
            && !shape.source_one_of[0].is_empty()
            && shape.source_one_of[0].len() <= 16;

        for &test in &shape.field_index_tests {
            self.ops.push(VmOp::CheckFieldIndex { reg: reg_u8, test });
        }
        if !strip_tag && !shape.tags.is_empty() {
            self.ops.push(VmOp::CheckTag {
                reg: reg_u8,
                tags: shape.tags.clone(),
            });
        }
        let op_allow = if strip_op {
            OpSpellingFilter::Any
        } else {
            shape.op_spellings.clone()
        };
        if !matches!(op_allow, OpSpellingFilter::Any) || !shape.exclude_op_spellings.is_empty() {
            self.ops.push(VmOp::CheckOp {
                reg: reg_u8,
                data: Box::new(OpCheckData {
                    allow: op_allow,
                    exclude: shape.exclude_op_spellings.clone(),
                }),
            });
        }
        let src_allow = if strip_source {
            Box::new([])
        } else {
            shape.source_one_of.clone()
        };
        if !src_allow.is_empty() || !shape.exclude_source_one_of.is_empty() {
            self.ops.push(VmOp::CheckSource {
                reg: reg_u8,
                data: Box::new(SourceCheckData {
                    allow: src_allow,
                    exclude: shape.exclude_source_one_of.clone(),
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

        let mut rem_matches = Vec::new();
        for re in &shape.matches {
            if let CompiledRegex::StartsWith(p) = re {
                self.ops.push(VmOp::CheckPrefix {
                    reg: reg_u8,
                    prefix: p.clone(),
                });
            } else {
                rem_matches.push(re.clone());
            }
        }
        let mut rem_excludes = Vec::new();
        for re in &shape.excludes {
            if let CompiledRegex::StartsWith(p) = re {
                self.ops.push(VmOp::ExcludePrefix {
                    reg: reg_u8,
                    prefix: p.clone(),
                });
            } else {
                rem_excludes.push(re.clone());
            }
        }
        if !rem_matches.is_empty() || !rem_excludes.is_empty() {
            self.ops.push(VmOp::CheckRegex {
                reg: reg_u8,
                data: Box::new(RegexCheckData {
                    needles: shape.required_needles.clone(),
                    matches: rem_matches.into_boxed_slice(),
                    excludes: rem_excludes.into_boxed_slice(),
                }),
            });
        }

        let mut fact_order: Vec<usize> = (0..shape.fact_tests.len()).collect();
        fact_order.sort_by_key(|&i| vm_analysis::fact_cost_rank(shape.fact_tests[i].property));
        for i in fact_order {
            let ft = &shape.fact_tests[i];
            let bit = fact_proven_bit(ft.property);
            if trie_proven
                && bit.0 != 0
                && (proven_facts.0 & bit.0) != 0
                && shape
                    .fact_tests
                    .iter()
                    .filter(|t| t.property == ft.property)
                    .count()
                    == 1
                && match (ft.operator, &ft.expected) {
                    (Comparison::Equal, CompiledFactConst::Bytes(b)) => !b.is_empty(),
                    (Comparison::In, CompiledFactConst::ByteSet(bs)) => {
                        !bs.is_empty() && bs.len() <= 16 && bs.iter().all(|b| !b.is_empty())
                    }
                    _ => false,
                }
            {
                continue;
            }
            match &ft.expected {
                CompiledFactConst::Number(expected) => self.ops.push(VmOp::CheckFactNum {
                    reg: reg_u8,
                    prop: ft.property,
                    op: ft.operator,
                    expected: *expected,
                }),
                CompiledFactConst::Bytes(expected) => self.ops.push(VmOp::CheckFactBytes {
                    reg: reg_u8,
                    prop: ft.property,
                    op: ft.operator,
                    expected: expected.clone(),
                }),
                CompiledFactConst::ByteSet(_) | CompiledFactConst::Regex(_) => {
                    self.ops.push(VmOp::CheckFact {
                        reg: reg_u8,
                        test: Box::new(ft.clone()),
                    });
                }
            }
        }
        for group in &shape.fact_or_tests {
            self.ops.push(VmOp::CheckFactOr {
                reg: reg_u8,
                tests: group.clone(),
            });
        }

        for jt in &shape.join_tests {
            let join_idx =
                u16::try_from(self.joins.len()).map_err(|_| DirectCompileError::InvalidCapture)?;
            self.joins.push(jt.clone());
            self.ops.push(VmOp::CheckJoin {
                self_reg: reg_u8,
                join_idx,
            });
        }
        Ok(())
    }
}

pub(super) fn compile_vm(
    root: &CompiledShape,
    proven_parent: Flag,
    proven_facts: ProvenFacts,
    proven_edges: ProvenEdges,
    track_anc_all: Flag,
) -> Result<VmProgram, DirectCompileError> {
    let mut b = VmBuilder {
        ops: Vec::with_capacity(VM_INIT_CAP),
        joins: Vec::new(),
        needles: Vec::new(),
        max_slots: Count(0),
        track_anc_all,
    };
    let mut next_reg = VmReg(1);
    b.emit_shape(
        root,
        VmReg(0),
        &mut next_reg,
        VmRootStep::Root,
        ExportCaps::Export,
        Count(0),
        proven_parent,
        proven_facts,
        proven_edges,
    )?;
    b.ops.push(VmOp::Emit);
    Ok(VmProgram {
        ops: b.ops.into_boxed_slice(),
        joins: b.joins.into_boxed_slice(),
        needles: b.needles.into_boxed_slice(),
    })
}

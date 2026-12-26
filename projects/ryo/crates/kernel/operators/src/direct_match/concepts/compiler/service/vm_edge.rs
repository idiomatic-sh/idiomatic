//! Edge axis instruction emission for `VmBuilder`.

use super::super::types::{
    ExportCaps, ProvenEdges, ProvenFacts, TokenScopeNeed, VmBuilder, VmReg, VmRootStep,
};
use super::{classify, shape, vm_analysis};
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, CacheMode, CapturePattern, ChildAxisData, DescAxisData, FieldScope, InlineKindsMatch,
    KeyOrigin, KindFilter, NeedleSlot, NodeAxisData, SemanticEdgeData, SibAxisData, SibPosFilter,
    SlotTarget, TokScope, VmOp,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{CompiledEdge, MAX_VM_REGS};
use ryo_language::walk::concepts::syntax_tree::schema::{SemanticEdge, TokenSelection};
use ryo_language::{Count, FieldCode, Flag, KindBits};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, MatchElement, Navigation, Seal,
};

impl VmBuilder {
    pub(super) fn emit_edge(
        &mut self,
        edge: &CompiledEdge,
        src: VmReg,
        next_reg: &mut VmReg,
        export_caps: ExportCaps,
        slots_so_far: &mut Count,
    ) -> Result<(), DirectCompileError> {
        let dst = *next_reg;
        if usize::from(dst.0) >= MAX_VM_REGS {
            return Err(DirectCompileError::InvalidCapture);
        }
        let target = &edge.target;
        let sub_export = if export_caps == ExportCaps::Export
            && classify::bind_seal(edge.seal) == Flag::Raised
            && target.has_captures == Flag::Raised
        {
            ExportCaps::Export
        } else {
            ExportCaps::Probe
        };
        let mut child_next_reg = VmReg(
            dst.0
                .checked_add(1)
                .ok_or(DirectCompileError::InvalidCapture)?,
        );
        let keyed = !matches!(edge.key, EdgeKey::Unkeyed);
        let exec = vm_analysis::resolve_axis_exec(edge.seal, sub_export);
        let kinds = KindFilter::from((target.kinds.as_ref(), target.kind_mask));
        let tok_scope = match vm_analysis::token_scope_need(target) {
            TokenScopeNeed::All => TokScope::All,
            TokenScopeNeed::SignificantOnly => TokScope::SignificantOnly,
            TokenScopeNeed::Filtered => match target.kind_mask {
                TokenSelection::All => TokScope::All,
                TokenSelection::SignificantOnly => TokScope::SignificantOnly,
                TokenSelection::Only(m) => TokScope::Filtered(Box::new(m)),
            },
        };
        let pos_filter = match (target.requires_after, target.requires_before) {
            (Flag::Lowered, Flag::Lowered) => SibPosFilter::Any,
            (Flag::Raised, Flag::Lowered) => SibPosFilter::NeedsPrev,
            (Flag::Lowered, Flag::Raised) => SibPosFilter::NeedsNext,
            (Flag::Raised, Flag::Raised) => SibPosFilter::NeedsBoth,
        };
        let push_anc = if self.track_anc_all == Flag::Raised || target.needs_parent == Flag::Raised {
            AncScope::Track
        } else {
            AncScope::None
        };
        let sub_anc = if self.track_anc_all == Flag::Raised
            || vm_analysis::shape_needs_anc(target) == Flag::Raised
        {
            AncScope::Track
        } else {
            AncScope::None
        };

        let op_idx = self.ops.len();
        let src_u8 = src.0;
        let dst_u8 = dst.0;
        let placeholder = match edge.navigation {
            Navigation::Field(_) | Navigation::Child
                if keyed
                    && target.element == MatchElement::Node
                    && matches!(edge.through, EdgePath::Direct)
                    && pos_filter == SibPosFilter::Any
                    && target.field_index_tests.is_empty() =>
            {
                let origin = match edge.key {
                    EdgeKey::Equal { sibling, .. }
                        if matches!(target.capture_pattern, CapturePattern::Whole)
                            && match target.capture {
                                CaptureMode::Project => sibling == Count(0),
                                CaptureMode::Operand(s) => sibling == s,
                                CaptureMode::Local => false,
                            } =>
                    {
                        KeyOrigin::Root
                    }
                    _ => KeyOrigin::Nested,
                };
                let cache = if vm_analysis::shape_has_key(target) == Flag::Lowered {
                    CacheMode::Cacheable
                } else {
                    CacheMode::Uncached
                };
                VmOp::SiblingAxis(Box::new(SibAxisData {
                    src: src_u8,
                    dst: dst_u8,
                    sub_len: 0,
                    edge_id: edge.id,
                    nav: edge.navigation,
                    element: target.element,
                    kinds,
                    key_mode: classify::resolve_sib_key(edge.key, origin, cache),
                    order_guard: edge.order_guard,
                    exec,
                    anc: push_anc,
                }))
            }
            Navigation::Field(field)
                if target.element == MatchElement::Node
                    && matches!(edge.through, EdgePath::Direct)
                    && pos_filter == SibPosFilter::Any =>
            {
                if let InlineKindsMatch::Inline(inline_k) = InlineKindsMatch::from(&kinds) {
                    VmOp::FieldNode {
                        src: src_u8,
                        dst: dst_u8,
                        field,
                        kinds: inline_k,
                        sub_len: 0,
                        exec,
                        anc: push_anc,
                    }
                } else {
                    VmOp::FieldNodeMulti(Box::new(NodeAxisData {
                        src: src_u8,
                        dst: dst_u8,
                        sub_len: 0,
                        field,
                        kinds,
                        stops: Box::new([]),
                        exec,
                        anc: push_anc,
                    }))
                }
            }
            Navigation::Field(field) => VmOp::ChildAxis(Box::new(ChildAxisData {
                src: src_u8,
                dst: dst_u8,
                sub_len: 0,
                field: FieldScope::Field(field),
                element: target.element,
                kinds,
                tok_scope,
                through: shape::compile_child_through(&edge.through)?,
                pos_filter,
                exec,
                anc: push_anc,
            })),
            Navigation::Child => VmOp::ChildAxis(Box::new(ChildAxisData {
                src: src_u8,
                dst: dst_u8,
                sub_len: 0,
                field: FieldScope::Any,
                element: target.element,
                kinds,
                tok_scope,
                through: shape::compile_child_through(&edge.through)?,
                pos_filter,
                exec,
                anc: push_anc,
            })),
            Navigation::Declaration | Navigation::Shadowed => {
                let edge = if edge.navigation == Navigation::Declaration {
                    SemanticEdge::Declaration
                } else {
                    SemanticEdge::Shadowed
                };
                VmOp::SemanticEdge(Box::new(SemanticEdgeData {
                    src: src_u8,
                    dst: dst_u8,
                    sub_len: 0,
                    edge,
                    kinds,
                    exec,
                    anc: sub_anc,
                }))
            }
            Navigation::Parent => {
                if let InlineKindsMatch::Inline(inline_k) = InlineKindsMatch::from(&kinds) {
                    VmOp::ParentNode {
                        src: src_u8,
                        dst: dst_u8,
                        kinds: inline_k,
                        sub_len: 0,
                        exec,
                        anc: sub_anc,
                    }
                } else {
                    VmOp::ParentNodeMulti(Box::new(NodeAxisData {
                        src: src_u8,
                        dst: dst_u8,
                        sub_len: 0,
                        field: FieldCode(0),
                        kinds,
                        stops: Box::new([]),
                        exec,
                        anc: sub_anc,
                    }))
                }
            }
            Navigation::Nearest => {
                let stops: Box<[KindBits]> = match &edge.through {
                    EdgePath::Outside(ks) => ks.as_slice().into(),
                    _ => Box::new([]),
                };
                VmOp::NearestNode(Box::new(NodeAxisData {
                    src: src_u8,
                    dst: dst_u8,
                    sub_len: 0,
                    field: FieldCode(0),
                    kinds,
                    stops,
                    exec,
                    anc: sub_anc,
                }))
            }
            Navigation::Ancestor => {
                let stops: Box<[KindBits]> = match &edge.through {
                    EdgePath::Outside(ks) => ks.as_slice().into(),
                    _ => Box::new([]),
                };
                VmOp::AncestorNode(Box::new(NodeAxisData {
                    src: src_u8,
                    dst: dst_u8,
                    sub_len: 0,
                    field: FieldCode(0),
                    kinds,
                    stops,
                    exec,
                    anc: sub_anc,
                }))
            }
            Navigation::Descendant => {
                let stops: Box<[KindBits]> = match &edge.through {
                    EdgePath::Outside(ks) => ks.as_slice().into(),
                    _ => Box::new([]),
                };
                let needles_idx = if target.required_needles.is_empty() {
                    NeedleSlot::Absent
                } else {
                    let idx = u16::try_from(self.needles.len())
                        .map_err(|_| DirectCompileError::InvalidCapture)?;
                    self.needles.push(target.required_needles.clone());
                    NeedleSlot::At(idx)
                };
                let dyn_needle_slot = if !matches!(edge.seal, Seal::Absent | Seal::Count(Count(0)))
                {
                    vm_analysis::find_dyn_text_needle(target)
                } else {
                    SlotTarget::Absent
                };
                VmOp::DescendantAxis(Box::new(DescAxisData {
                    src: src_u8,
                    dst: dst_u8,
                    sub_len: 0,
                    element: target.element,
                    kinds,
                    tok_scope,
                    stops,
                    skip_mask: Box::new(edge.skip_descend_mask),
                    needles_idx,
                    dyn_needle_slot,
                    exec,
                }))
            }
            Navigation::After
            | Navigation::Before
            | Navigation::Prev
            | Navigation::Prior
            | Navigation::Next
            | Navigation::Leading => {
                let origin = match edge.key {
                    EdgeKey::Equal { sibling, .. }
                        if matches!(target.capture_pattern, CapturePattern::Whole)
                            && match target.capture {
                                CaptureMode::Project => sibling == Count(0),
                                CaptureMode::Operand(s) => sibling == s,
                                CaptureMode::Local => false,
                            } =>
                    {
                        KeyOrigin::Root
                    }
                    _ => KeyOrigin::Nested,
                };
                let cache = if vm_analysis::shape_has_key(target) == Flag::Lowered {
                    CacheMode::Cacheable
                } else {
                    CacheMode::Uncached
                };
                VmOp::SiblingAxis(Box::new(SibAxisData {
                    src: src_u8,
                    dst: dst_u8,
                    sub_len: 0,
                    edge_id: edge.id,
                    nav: edge.navigation,
                    element: target.element,
                    kinds,
                    key_mode: classify::resolve_sib_key(edge.key, origin, cache),
                    order_guard: edge.order_guard,
                    exec,
                    anc: AncScope::None,
                }))
            }
        };
        self.ops.push(placeholder);

        let before_max = self.max_slots;
        let child_export = if sub_export == ExportCaps::Export || keyed {
            ExportCaps::Export
        } else {
            ExportCaps::Probe
        };
        self.emit_shape(
            target,
            dst,
            &mut child_next_reg,
            VmRootStep::Nested,
            child_export,
            *slots_so_far,
            Flag::Lowered,
            ProvenFacts::default(),
            ProvenEdges::default(),
        )?;
        if sub_export == ExportCaps::Export {
            *next_reg = child_next_reg;
            *slots_so_far = Count(self.max_slots.0.max(before_max.0));
        }
        self.ops.push(VmOp::EndSub);

        let sub_len = u16::try_from(self.ops.len() - op_idx)
            .map_err(|_| DirectCompileError::InvalidCapture)?;
        match &mut self.ops[op_idx] {
            VmOp::FieldNode { sub_len: l, .. } | VmOp::ParentNode { sub_len: l, .. } => {
                *l = sub_len;
            }
            VmOp::FieldNodeMulti(d)
            | VmOp::ParentNodeMulti(d)
            | VmOp::NearestNode(d)
            | VmOp::AncestorNode(d) => d.sub_len = sub_len,
            VmOp::SemanticEdge(d) => d.sub_len = sub_len,
            VmOp::ChildAxis(d) => d.sub_len = sub_len,
            VmOp::DescendantAxis(d) => d.sub_len = sub_len,
            VmOp::SiblingAxis(d) => d.sub_len = sub_len,
            _ => {}
        }
        Ok(())
    }
}

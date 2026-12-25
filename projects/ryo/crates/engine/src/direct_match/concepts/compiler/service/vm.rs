//! Flat register bytecode VM compiler lowering `CompiledShape` into compact `VmProgram`.

use super::bind_seal;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{
    AncScope, AxisExec, CapturePattern, ChildAxisData, CompiledEdge, CompiledFactConst,
    CompiledJoinTest, CompiledRegex, CompiledShape, DescAxisData, KindFilter, LineExact,
    MAX_VM_REGS, MAX_VM_SLOTS, NodeAxisData, OpCheckData, OpSpellingFilter, RegexCheckData,
    RequiredNeedle, SibAxisData, SibPosFilter, SourceCheckData, TokScope, VmOp, VmProgram,
    resolve_sib_key,
};
use ryo_language::walk::concepts::syntax_tree::schema::TokenSelection;
use ryo_language::{Count, FieldCode, Flag};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, MatchElement, Navigation, Seal,
};

struct VmBuilder {
    ops: Vec<VmOp>,
    joins: Vec<CompiledJoinTest>,
    needles: Vec<Box<[RequiredNeedle]>>,
    max_slots: usize,
}

impl VmBuilder {
    fn new() -> Self {
        Self {
            ops: Vec::with_capacity(16),
            joins: Vec::new(),
            needles: Vec::new(),
            max_slots: 0,
        }
    }

    fn emit_shape(
        &mut self,
        shape: &CompiledShape,
        reg: u8,
        is_root: bool,
        export_caps: bool,
        slots_so_far: usize,
    ) -> Result<(), DirectCompileError> {
        if usize::from(reg) >= MAX_VM_REGS {
            return Err(DirectCompileError::InvalidCapture);
        }
        self.emit_local_checks(shape, reg, is_root)?;

        let mut next_slots = slots_so_far;
        let bound_slot = if export_caps {
            match shape.capture {
                CaptureMode::Project => Some(Count(0)),
                CaptureMode::Operand(c) => Some(c),
                CaptureMode::Local => None,
            }
        } else {
            None
        };
        let has_cap_pattern = !matches!(shape.capture_pattern, CapturePattern::Whole);
        let first_cap_dep = shape
            .edges
            .iter()
            .position(|e| {
                !matches!(e.key, EdgeKey::Unkeyed)
                    || e.row_independent == Flag::Lowered
                    || (bind_seal(e.seal) && e.target.has_captures == Flag::Raised)
            })
            .unwrap_or(shape.edges.len());

        for edge in &shape.edges[..first_cap_dep] {
            self.emit_edge(edge, reg, export_caps, &mut next_slots)?;
        }

        if bound_slot.is_some() || has_cap_pattern {
            if bound_slot.is_some() {
                next_slots += 1;
                if next_slots > MAX_VM_SLOTS {
                    return Err(DirectCompileError::InvalidCapture);
                }
                self.max_slots = self.max_slots.max(next_slots);
            }
            if let Some(sl) = bound_slot
                && matches!(shape.capture_pattern, CapturePattern::Whole)
            {
                self.ops.push(VmOp::CaptureWhole { reg, slot: sl });
            } else {
                self.ops.push(VmOp::CapturePattern {
                    reg,
                    slot: bound_slot,
                    pattern: Box::new(shape.capture_pattern.clone()),
                });
            }
        }

        for edge in &shape.edges[first_cap_dep..] {
            self.emit_edge(edge, reg, export_caps, &mut next_slots)?;
        }
        Ok(())
    }

    fn emit_local_checks(
        &mut self,
        shape: &CompiledShape,
        reg: u8,
        is_root: bool,
    ) -> Result<(), DirectCompileError> {
        let trie_proven = is_root && shape.element == MatchElement::Node;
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
            self.ops.push(VmOp::CheckFieldIndex { reg, test });
        }
        if !strip_tag && !shape.tags.is_empty() {
            self.ops.push(VmOp::CheckTag {
                reg,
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
                reg,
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
                reg,
                data: Box::new(SourceCheckData {
                    allow: src_allow,
                    exclude: shape.exclude_source_one_of.clone(),
                }),
            });
        }
        if shape.line_head == Flag::Raised || !matches!(shape.line_exact, LineExact::Any) {
            self.ops.push(VmOp::CheckLine {
                reg,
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
                    reg,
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
                    reg,
                    prefix: p.clone(),
                });
            } else {
                rem_excludes.push(re.clone());
            }
        }
        if !rem_matches.is_empty() || !rem_excludes.is_empty() {
            self.ops.push(VmOp::CheckRegex {
                reg,
                data: Box::new(RegexCheckData {
                    needles: shape.required_needles.clone(),
                    matches: rem_matches.into_boxed_slice(),
                    excludes: rem_excludes.into_boxed_slice(),
                }),
            });
        }

        let mut fact_order: Vec<usize> = (0..shape.fact_tests.len()).collect();
        fact_order.sort_by_key(|&i| fact_cost_rank(shape.fact_tests[i].property));
        for i in fact_order {
            let ft = &shape.fact_tests[i];
            match &ft.expected {
                CompiledFactConst::Number(expected) => self.ops.push(VmOp::CheckFactNum {
                    reg,
                    prop: ft.property,
                    op: ft.operator,
                    expected: *expected,
                }),
                CompiledFactConst::Bytes(expected) => self.ops.push(VmOp::CheckFactBytes {
                    reg,
                    prop: ft.property,
                    op: ft.operator,
                    expected: expected.clone(),
                }),
                CompiledFactConst::ByteSet(_) | CompiledFactConst::Regex(_) => {
                    self.ops.push(VmOp::CheckFact {
                        reg,
                        test: Box::new(ft.clone()),
                    });
                }
            }
        }
        for group in &shape.fact_or_tests {
            self.ops.push(VmOp::CheckFactOr {
                reg,
                tests: group.clone(),
            });
        }

        for jt in &shape.join_tests {
            let join_idx =
                u16::try_from(self.joins.len()).map_err(|_e| DirectCompileError::InvalidCapture)?;
            self.joins.push(jt.clone());
            self.ops.push(VmOp::CheckJoin {
                self_reg: reg,
                join_idx,
            });
        }
        Ok(())
    }

    fn emit_edge(
        &mut self,
        edge: &CompiledEdge,
        src: u8,
        export_caps: bool,
        slots_so_far: &mut usize,
    ) -> Result<(), DirectCompileError> {
        let dst = src
            .checked_add(1)
            .ok_or(DirectCompileError::InvalidCapture)?;
        if usize::from(dst) >= MAX_VM_REGS {
            return Err(DirectCompileError::InvalidCapture);
        }
        let target = &edge.target;
        let sub_export = export_caps && bind_seal(edge.seal) && target.has_captures == Flag::Raised;
        let keyed = !matches!(edge.key, EdgeKey::Unkeyed);
        let exec = resolve_axis_exec(edge.seal, sub_export);
        let kinds = KindFilter::from_kinds(&target.kinds, target.kind_mask);
        let tok_scope = if all_toks(target) {
            TokScope::All
        } else {
            match target.kind_mask {
                TokenSelection::All => TokScope::All,
                TokenSelection::Only(m) => TokScope::Filtered(Box::new(m)),
            }
        };
        let pos_filter = match (target.requires_after, target.requires_before) {
            (Flag::Lowered, Flag::Lowered) => SibPosFilter::Any,
            (Flag::Raised, Flag::Lowered) => SibPosFilter::NeedsPrev,
            (Flag::Lowered, Flag::Raised) => SibPosFilter::NeedsNext,
            (Flag::Raised, Flag::Raised) => SibPosFilter::NeedsBoth,
        };
        let push_anc = if target.needs_parent == Flag::Raised {
            AncScope::Track
        } else {
            AncScope::None
        };
        let sub_anc = if shape_needs_anc(target) {
            AncScope::Track
        } else {
            AncScope::None
        };

        let op_idx = self.ops.len();
        let placeholder = match edge.navigation {
            Navigation::Field(field)
                if target.element == MatchElement::Node
                    && matches!(edge.through, EdgePath::Direct)
                    && pos_filter == SibPosFilter::Any =>
            {
                if let Some(inline_k) = kinds.as_inline() {
                    VmOp::FieldNode {
                        src,
                        dst,
                        field,
                        kinds: inline_k,
                        sub_len: 0,
                        exec,
                        anc: push_anc,
                    }
                } else {
                    VmOp::FieldNodeMulti(Box::new(NodeAxisData {
                        src,
                        dst,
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
                src,
                dst,
                sub_len: 0,
                field: Some(field),
                element: target.element,
                kinds,
                tok_scope,
                through: edge.through.clone(),
                pos_filter,
                exec,
                anc: push_anc,
            })),
            Navigation::Child => VmOp::ChildAxis(Box::new(ChildAxisData {
                src,
                dst,
                sub_len: 0,
                field: None,
                element: target.element,
                kinds,
                tok_scope,
                through: edge.through.clone(),
                pos_filter,
                exec,
                anc: push_anc,
            })),
            Navigation::Parent => {
                if let Some(inline_k) = kinds.as_inline() {
                    VmOp::ParentNode {
                        src,
                        dst,
                        kinds: inline_k,
                        sub_len: 0,
                        exec,
                        anc: sub_anc,
                    }
                } else {
                    VmOp::ParentNodeMulti(Box::new(NodeAxisData {
                        src,
                        dst,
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
                let stops: Box<[ryo_language::KindBits]> = match &edge.through {
                    EdgePath::Outside(ks) => ks.as_slice().into(),
                    _ => Box::new([]),
                };
                VmOp::NearestNode(Box::new(NodeAxisData {
                    src,
                    dst,
                    sub_len: 0,
                    field: FieldCode(0),
                    kinds,
                    stops,
                    exec,
                    anc: sub_anc,
                }))
            }
            Navigation::Ancestor => {
                let stops: Box<[ryo_language::KindBits]> = match &edge.through {
                    EdgePath::Outside(ks) => ks.as_slice().into(),
                    _ => Box::new([]),
                };
                VmOp::AncestorNode(Box::new(NodeAxisData {
                    src,
                    dst,
                    sub_len: 0,
                    field: FieldCode(0),
                    kinds,
                    stops,
                    exec,
                    anc: sub_anc,
                }))
            }
            Navigation::Descendant => {
                let stops: Box<[ryo_language::KindBits]> = match &edge.through {
                    EdgePath::Outside(ks) => ks.as_slice().into(),
                    _ => Box::new([]),
                };
                let needles_idx = if target.required_needles.is_empty() {
                    None
                } else {
                    let idx = u16::try_from(self.needles.len())
                        .map_err(|_e| DirectCompileError::InvalidCapture)?;
                    self.needles.push(target.required_needles.clone());
                    Some(idx)
                };
                let dyn_needle_slot = if !matches!(
                    edge.seal,
                    Seal::Absent | Seal::Count(Count(0))
                ) {
                    find_dyn_text_needle(target)
                } else {
                    None
                };
                VmOp::DescendantAxis(Box::new(DescAxisData {
                    src,
                    dst,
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
                let key_is_root = match edge.key {
                    EdgeKey::Equal { sibling, .. } => {
                        matches!(target.capture_pattern, CapturePattern::Whole)
                            && match target.capture {
                                CaptureMode::Project => sibling == Count(0),
                                CaptureMode::Operand(s) => sibling == s,
                                CaptureMode::Local => false,
                            }
                    }
                    EdgeKey::Unkeyed => false,
                };
                VmOp::SiblingAxis(Box::new(SibAxisData {
                    src,
                    dst,
                    sub_len: 0,
                    edge_id: edge.id,
                    nav: edge.navigation,
                    element: target.element,
                    kinds,
                    key_mode: resolve_sib_key(edge.key, key_is_root, !shape_has_key(target)),
                    exec,
                }))
            }
        };
        self.ops.push(placeholder);

        let before_max = self.max_slots;
        self.emit_shape(target, dst, false, sub_export || keyed, *slots_so_far)?;
        if sub_export {
            *slots_so_far = self.max_slots.max(before_max);
        }
        self.ops.push(VmOp::EndSub);

        let sub_len = u16::try_from(self.ops.len() - op_idx)
            .map_err(|_e| DirectCompileError::InvalidCapture)?;
        match &mut self.ops[op_idx] {
            VmOp::FieldNode { sub_len: l, .. } | VmOp::ParentNode { sub_len: l, .. } => {
                *l = sub_len;
            }
            VmOp::FieldNodeMulti(d)
            | VmOp::ParentNodeMulti(d)
            | VmOp::NearestNode(d)
            | VmOp::AncestorNode(d) => d.sub_len = sub_len,
            VmOp::ChildAxis(d) => d.sub_len = sub_len,
            VmOp::DescendantAxis(d) => d.sub_len = sub_len,
            VmOp::SiblingAxis(d) => d.sub_len = sub_len,
            _ => {}
        }
        Ok(())
    }
}

const fn resolve_axis_exec(seal: Seal, export_caps: bool) -> AxisExec {
    match (seal, export_caps) {
        (Seal::Absent, _) | (Seal::Count(Count(0)), _) => AxisExec::ProbeAbsent,
        (Seal::Exists | Seal::First | Seal::Last, false) => AxisExec::ProbeExists,
        (Seal::Count(n), false) => AxisExec::ProbeCount(n.0 as u32),
        (Seal::MoreThan(n), false) => AxisExec::ProbeMoreThan(n.0 as u32),
        (Seal::Exists, true) => AxisExec::StreamExists,
        (Seal::First, true) => AxisExec::StreamFirst,
        (Seal::Last, true) => AxisExec::CollectLast,
        (Seal::Count(n), true) => AxisExec::CollectCount(n.0 as u32),
        (Seal::MoreThan(n), true) => AxisExec::CollectMoreThan(n.0 as u32),
    }
}

fn all_toks(shape: &CompiledShape) -> bool {
    shape.uses_index == Flag::Raised
        || shape.edges.iter().any(|e| {
            matches!(
                e.navigation,
                Navigation::After
                    | Navigation::Before
                    | Navigation::Prev
                    | Navigation::Prior
                    | Navigation::Next
                    | Navigation::Leading
            )
        })
}

fn shape_has_key(shape: &CompiledShape) -> bool {
    shape
        .edges
        .iter()
        .any(|e| !matches!(e.key, EdgeKey::Unkeyed) || shape_has_key(&e.target))
}

/// Find an outer slot whose exact `.text` bytes are required inside a descendant subtree via `Equal` join.
fn find_dyn_text_needle(shape: &CompiledShape) -> Option<Count> {
    use crate::direct_match::schema::JoinAffix;
    use ryo_plan::pattern_plan::types::{Comparison, MatchProperty};
    for jt in &shape.join_tests {
        if jt.operator == Comparison::Equal
            && jt.self_prop == MatchProperty::Text
            && jt.other_prop == MatchProperty::Text
            && matches!(jt.self_affix, JoinAffix::None)
            && matches!(jt.other_affix, JoinAffix::None)
        {
            return Some(jt.other_slot);
        }
    }
    for e in &shape.edges {
        if matches!(
            e.navigation,
            Navigation::Field(_) | Navigation::Child | Navigation::Descendant
        ) && !matches!(e.seal, Seal::Absent | Seal::Count(Count(0)))
            && let Some(slot) = find_dyn_text_needle(&e.target)
        {
            return Some(slot);
        }
    }
    None
}

fn shape_needs_anc(shape: &CompiledShape) -> bool {
    shape.edges.iter().any(|e| {
        matches!(
            e.navigation,
            Navigation::Parent
                | Navigation::Nearest
                | Navigation::Ancestor
                | Navigation::After
                | Navigation::Before
                | Navigation::Prev
                | Navigation::Prior
                | Navigation::Next
                | Navigation::Leading
        ) || shape_needs_anc(&e.target)
    })
}

/// Order local fact tests so cheap pure-AST facts run before semantic/CFG/regex facts.
const fn fact_cost_rank(prop: ryo_language::SyntaxProperty) -> u8 {
    use ryo_language::SyntaxProperty;
    match prop {
        SyntaxProperty::StaticName
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericWidth
        | SyntaxProperty::NumericExact
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::NumericIntegerGroup
        | SyntaxProperty::NumericFractionGroup
        | SyntaxProperty::NumericIntegerLength
        | SyntaxProperty::NumericFractionLength
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem => 0,
        SyntaxProperty::ExpressionPure | SyntaxProperty::ExpressionKey => 1,
        SyntaxProperty::QualifiedName
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::ScopeId => 2,
        SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::PatternReference
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue => 3,
    }
}

pub(super) fn compile_vm(root: &CompiledShape) -> Result<VmProgram, DirectCompileError> {
    let mut b = VmBuilder::new();
    b.emit_shape(root, 0, true, true, 0)?;
    b.ops.push(VmOp::Emit);
    Ok(VmProgram {
        ops: b.ops.into_boxed_slice(),
        joins: b.joins.into_boxed_slice(),
        needles: b.needles.into_boxed_slice(),
    })
}

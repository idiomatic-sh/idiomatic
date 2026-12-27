//! Flat register bytecode VM compiler lowering `CompiledShape` into compact `VmProgram`.

use super::super::constants::{
    PROVEN_BINDING_ACCESS, PROVEN_BINDING_KIND, PROVEN_BINDING_READS_ZERO, PROVEN_BINDING_STATE,
    PROVEN_BINDING_TARGET, PROVEN_BINDING_VALUE_READS_ZERO, PROVEN_EXPRESSION_PURE_ZERO,
    PROVEN_FLOW_IMPLICIT_RETURN_ZERO, PROVEN_FLOW_REACHABLE_ZERO, PROVEN_NUMERIC_EXACT_ZERO,
    PROVEN_QUALIFIED_NAME, PROVEN_STATIC_NAME, PROVEN_STRING_ESCAPED_ZERO, VM_INIT_CAP,
};
use super::super::types::{ExportCaps, ProvenEdges, ProvenFacts, VmBuilder, VmReg, VmRootStep};
use super::{classify, vm_analysis, vm_edge};
use crate::direct_match::concepts::vm_ir::ops::{
    OpCheckData, RegexCheckData, SourceCheckData, VmOp, VmProgram, VmTupleSetCheck,
};
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, CapturePattern, CompiledFactConst, CompiledFactTest, CompiledRegex, LineExact,
    OpSpellingFilter, SlotTarget,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{CompiledShape, MAX_VM_REGS, MAX_VM_SLOTS};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{CaptureMode, Comparison, EdgeKey, MatchElement};
use std::collections::BTreeSet;
use std::mem;

/// Context for emitting a single shape into a `VmBuilder`.
#[derive(Clone, Copy)]
pub(super) struct EmitShapeCtx {
    /// Target register holding the matched node or token.
    pub(super) reg: VmReg,
    /// Whether this shape is the clause root or a nested edge target.
    pub(super) step: VmRootStep,
    /// Whether captures in this shape are exported or probed only.
    pub(super) export_caps: ExportCaps,
    /// Number of capture slots allocated before entering this shape.
    pub(super) slots_so_far: Count,
}

/// Trie-proven predicates that the root VM program may omit.
#[derive(Clone, Copy)]
pub(super) struct EmitProven {
    /// Bitmask of root fact tests proven by the trie.
    pub(super) facts: ProvenFacts,
    /// Bitmask of root edge indices proven by the trie.
    pub(super) edges: ProvenEdges,
}

impl EmitProven {
    /// Empty proven-predicate set used for nested edge targets.
    pub(super) const NONE: Self = Self {
        facts: ProvenFacts(0),
        edges: ProvenEdges(0),
    };
}

/// Compilation inputs shared across the root shape lowering pass.
pub(super) struct VmCompileConfig {
    /// Trie-proven root predicates eligible for elision.
    pub(super) proven: EmitProven,
    /// Whether every axis must track ancestor pointers.
    pub(super) track_anc_all: Flag,
    /// Bitmask of capture slots whose owner node is referenced by conditions.
    pub(super) owner_dep_slots: u64,
    /// Language node-kind mask used to identify node-only targets.
    pub(super) node_kinds: KindMask,
    /// Capture slots read outside their binding edge.
    pub(super) live_slots: BTreeSet<Count>,
}

/// Maps a syntax property to its trie-proven bitmask flag, or zero if not trie-tracked.
const fn fact_proven_bit(prop: SyntaxProperty) -> ProvenFacts {
    ProvenFacts(match prop {
        SyntaxProperty::StaticName => PROVEN_STATIC_NAME,
        SyntaxProperty::QualifiedName => PROVEN_QUALIFIED_NAME,
        SyntaxProperty::BindingState => PROVEN_BINDING_STATE,
        SyntaxProperty::BindingAccess => PROVEN_BINDING_ACCESS,
        SyntaxProperty::BindingKind => PROVEN_BINDING_KIND,
        SyntaxProperty::BindingTarget => PROVEN_BINDING_TARGET,
        SyntaxProperty::BindingReads => PROVEN_BINDING_READS_ZERO,
        SyntaxProperty::BindingValueReads => PROVEN_BINDING_VALUE_READS_ZERO,
        SyntaxProperty::NumericExact => PROVEN_NUMERIC_EXACT_ZERO,
        SyntaxProperty::StringEscaped => PROVEN_STRING_ESCAPED_ZERO,
        SyntaxProperty::ExpressionPure => PROVEN_EXPRESSION_PURE_ZERO,
        SyntaxProperty::FlowReachable => PROVEN_FLOW_REACHABLE_ZERO,
        SyntaxProperty::FlowImplicitReturn => PROVEN_FLOW_IMPLICIT_RETURN_ZERO,
        SyntaxProperty::ExpressionKey
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::RangeStart
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::ConstantKey
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::ScopeId
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternReference => 0,
    })
}

/// Returns whether a fact test is already satisfied by trie-proven root bits.
fn is_fact_proven(
    all_facts: &[CompiledFactTest],
    fact_test: &CompiledFactTest,
    proven_facts: ProvenFacts,
) -> Flag {
    let bit = fact_proven_bit(fact_test.property);
    let proven = bit.0 != 0
        && (proven_facts.0 & bit.0) != 0
        && all_facts
            .iter()
            .filter(|other| other.property == fact_test.property)
            .count()
            == 1
        && match (fact_test.operator, &fact_test.expected) {
            (Comparison::Equal, CompiledFactConst::Number(0)) => matches!(
                fact_test.property,
                SyntaxProperty::BindingReads
                    | SyntaxProperty::BindingValueReads
                    | SyntaxProperty::NumericExact
                    | SyntaxProperty::StringEscaped
                    | SyntaxProperty::ExpressionPure
                    | SyntaxProperty::FlowReachable
                    | SyntaxProperty::FlowImplicitReturn
            ),
            (Comparison::Equal, CompiledFactConst::Bytes(bytes)) => !bytes.is_empty(),
            (Comparison::In, CompiledFactConst::ByteSet(byte_set)) => {
                !byte_set.is_empty()
                    && byte_set.len() <= 64
                    && byte_set.iter().all(|bytes| !bytes.is_empty())
            }
            _ => false,
        };
    if proven { Flag::Raised } else { Flag::Lowered }
}

impl VmBuilder {
    /// Emits local checks, capture instructions, and child edges for `shape`.
    pub(super) fn emit_shape(
        &mut self,
        shape: &mut CompiledShape,
        ctx: EmitShapeCtx,
        next_reg: &mut VmReg,
        proven: EmitProven,
    ) -> Result<(), DirectCompileError> {
        if usize::from(ctx.reg.0) >= MAX_VM_REGS {
            return Err(DirectCompileError::InvalidCapture);
        }
        self.emit_local_checks(shape, ctx.reg, ctx.step, proven.facts)?;

        let is_proven_edge = |idx: Count| {
            ctx.step == VmRootStep::Root && idx.0 < 64 && (proven.edges.0 & (1_u64 << idx.0)) != 0
        };

        let mut next_slots = ctx.slots_so_far;
        let bound_slot = if ctx.export_caps == ExportCaps::Export {
            match shape.capture {
                CaptureMode::Project => SlotTarget::Slot(Count(0)),
                CaptureMode::Operand(slot_idx) | CaptureMode::KeyOnly(slot_idx) => {
                    SlotTarget::Slot(slot_idx)
                }
                CaptureMode::Local => SlotTarget::Absent,
            }
        } else {
            SlotTarget::Absent
        };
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
        for (idx, edge) in pre_edges.iter_mut().enumerate() {
            if is_proven_edge(Count(idx)) {
                continue;
            }
            vm_edge::emit_edge(
                self,
                edge,
                ctx.reg,
                next_reg,
                ctx.export_caps,
                &mut next_slots,
            )?;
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

        for (offset, edge) in post_edges.iter_mut().enumerate() {
            let idx = first_cap_dep + offset;
            if is_proven_edge(Count(idx)) {
                continue;
            }
            vm_edge::emit_edge(
                self,
                edge,
                ctx.reg,
                next_reg,
                ctx.export_caps,
                &mut next_slots,
            )?;
        }
        Ok(())
    }

    /// Emits local field-index, tag, operator, source, line, and regex checks for `shape`.
    fn emit_local_checks(
        &mut self,
        shape: &mut CompiledShape,
        reg: VmReg,
        step: VmRootStep,
        proven_facts: ProvenFacts,
    ) -> Result<(), DirectCompileError> {
        let reg_u8 = reg.0;
        let trie_proven = if step == VmRootStep::Root && shape.element == MatchElement::Node {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let strip_tag = trie_proven == Flag::Raised && shape.tags.len() == 1;
        let strip_op = trie_proven == Flag::Raised
            && matches!(
                &shape.op_spellings,
                OpSpellingFilter::OneOf(set) if !set.is_empty() && set.len() <= 8
            );
        let strip_source = trie_proven == Flag::Raised
            && shape.source_one_of.len() == 1
            && shape
                .source_one_of
                .first()
                .is_some_and(|first| !first.is_empty() && first.len() <= 64);

        for &test in &shape.field_index_tests {
            self.ops.push(VmOp::CheckFieldIndex { reg: reg_u8, test });
        }
        if !strip_tag && !shape.tags.is_empty() {
            self.ops.push(VmOp::CheckTag {
                reg: reg_u8,
                tags: mem::take(&mut shape.tags),
            });
        }
        let op_allow = if strip_op {
            OpSpellingFilter::Any
        } else {
            mem::replace(&mut shape.op_spellings, OpSpellingFilter::Any)
        };
        if !matches!(op_allow, OpSpellingFilter::Any) || !shape.exclude_op_spellings.is_empty() {
            self.ops.push(VmOp::CheckOp {
                reg: reg_u8,
                data: Box::new(OpCheckData {
                    allow: op_allow,
                    exclude: mem::take(&mut shape.exclude_op_spellings),
                }),
            });
        }
        let src_allow = if strip_source {
            Box::new([])
        } else {
            mem::take(&mut shape.source_one_of)
        };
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
        self.emit_regex_checks(shape, reg, step);
        let effective_proven_facts = if trie_proven == Flag::Raised {
            proven_facts
        } else {
            ProvenFacts(0)
        };
        self.emit_fact_and_join_checks(shape, reg, effective_proven_facts)
    }

    /// Emits prefix fast-path checks and remaining regex checks for `shape`.
    fn emit_regex_checks(&mut self, shape: &mut CompiledShape, reg: VmReg, step: VmRootStep) {
        let reg_u8 = reg.0;
        let mut rem_matches = Vec::new();
        for re in mem::take(&mut shape.matches) {
            if let CompiledRegex::StartsWith(prefix) = re {
                self.ops.push(VmOp::CheckPrefix {
                    reg: reg_u8,
                    prefix,
                });
            } else {
                rem_matches.push(re);
            }
        }
        let mut rem_excludes = Vec::new();
        for re in mem::take(&mut shape.excludes) {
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
    fn emit_fact_and_join_checks(
        &mut self,
        shape: &mut CompiledShape,
        reg: VmReg,
        proven_facts: ProvenFacts,
    ) -> Result<(), DirectCompileError> {
        let reg_u8 = reg.0;
        let raw_facts = mem::take(&mut shape.fact_tests);
        let mut pending_facts: Vec<(usize, CompiledFactTest)> = Vec::with_capacity(raw_facts.len());
        let mut keep_flags: Vec<Flag> = Vec::with_capacity(raw_facts.len());
        for ft in &raw_facts {
            keep_flags.push(
                if is_fact_proven(&raw_facts, ft, proven_facts) == Flag::Raised {
                    Flag::Lowered
                } else {
                    Flag::Raised
                },
            );
        }
        for (idx, (ft, keep)) in raw_facts.into_iter().zip(keep_flags).enumerate() {
            if keep == Flag::Raised {
                pending_facts.push((idx, ft));
            }
        }
        pending_facts
            .sort_unstable_by_key(|(idx, fact)| (vm_analysis::fact_cost_rank(fact.property), *idx));
        for (_, ft) in pending_facts {
            match ft.expected {
                CompiledFactConst::Number(expected) => self.ops.push(VmOp::CheckFactNum {
                    reg: reg_u8,
                    prop: ft.property,
                    op: ft.operator,
                    expected,
                }),
                CompiledFactConst::Bytes(expected) => self.ops.push(VmOp::CheckFactBytes {
                    reg: reg_u8,
                    prop: ft.property,
                    op: ft.operator,
                    expected,
                }),
                CompiledFactConst::ByteSet(_)
                | CompiledFactConst::BytesCi(_)
                | CompiledFactConst::ByteSetCi(_)
                | CompiledFactConst::Regex(_) => {
                    self.ops.push(VmOp::CheckFact {
                        reg: reg_u8,
                        test: Box::new(ft),
                    });
                }
            }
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

/// Compiles a root `CompiledShape` and trailing tuple-set checks into a `VmProgram`.
pub(super) fn compile_vm(
    root: &mut CompiledShape,
    config: VmCompileConfig,
    tuple_checks: Vec<VmTupleSetCheck>,
) -> Result<VmProgram, DirectCompileError> {
    let mut builder = VmBuilder {
        ops: Vec::with_capacity(VM_INIT_CAP),
        joins: Vec::new(),
        needles: Vec::new(),
        max_slots: Count(0),
        track_anc_all: config.track_anc_all,
        owner_dep_slots: config.owner_dep_slots,
        node_kinds: config.node_kinds,
        live_slots: config.live_slots,
    };
    let mut next_reg = VmReg(1);
    let root_ctx = EmitShapeCtx {
        reg: VmReg(0),
        step: VmRootStep::Root,
        export_caps: ExportCaps::Export,
        slots_so_far: Count(0),
    };
    builder.emit_shape(root, root_ctx, &mut next_reg, config.proven)?;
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

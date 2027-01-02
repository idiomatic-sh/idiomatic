//! Compile-time `SemanticSummaryMask` extraction and indexed `BindingRootClause` classification.

use super::super::schema::{BindingRootMatch, SlotMatchFilter};
use super::super::types::{ConditionSemanticAcc, DraftClause, FactInt, NodeSemanticFlags};
use super::classify;
use crate::direct_match::concepts::binding_root::schema::{BindingRootClause, RootKindCheck};
use crate::direct_match::concepts::compiler_shape::types::{CompilerBytes, SlotBitMask};
use crate::direct_match::concepts::program_ir::schema::{CompiledShape, TokenRootPresence};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, CompiledFactConst};
use crate::direct_match::schema::CompiledCondition;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingState, ParsedEnum};
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, SEMANTIC_SUMMARY_EMPTY, SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING,
    SEMANTIC_SUMMARY_HAS_IMPLICIT_RETURN, SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING,
    SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING, SEMANTIC_SUMMARY_HAS_UNBOUND_NAME,
    SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW, SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ,
    SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING, SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING,
    SemanticSummaryMask,
};
use ryo_language::{Count, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, MatchElement, MatchExtent, MatchProperty, MatchValue, Navigation,
};

/// Constructs an empty [`NodeSemanticFlags`] set.
const fn empty_semantic_flags() -> NodeSemanticFlags {
    NodeSemanticFlags {
        reads_zero: Flag::Lowered,
        reads_one: Flag::Lowered,
        value_reads_zero: Flag::Lowered,
        writes_pos: Flag::Lowered,
        unbound: Flag::Lowered,
        alt_decl: Flag::Lowered,
        shadowed: Flag::Lowered,
        unreachable_flow: Flag::Lowered,
        implicit_return: Flag::Lowered,
    }
}

impl NodeSemanticFlags {
    /// Convert observed node flags into their entailed [`SemanticSummaryMask`].
    fn to_summary_mask(self) -> SemanticSummaryMask {
        let mut mask = SEMANTIC_SUMMARY_EMPTY.0;
        if matches!(self.reads_zero, Flag::Raised) {
            mask |= SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING.0;
        }
        if matches!(self.reads_one, Flag::Raised) {
            mask |= SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING.0;
        }
        if matches!(self.value_reads_zero, Flag::Raised) {
            mask |= SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING.0;
        }
        if matches!(self.unbound, Flag::Raised) {
            mask |= SEMANTIC_SUMMARY_HAS_UNBOUND_NAME.0;
        }
        if matches!(self.alt_decl, Flag::Raised) {
            mask |= SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING.0;
        }
        if matches!(self.shadowed, Flag::Raised) {
            mask |= SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING.0;
        }
        if matches!(self.unreachable_flow, Flag::Raised) {
            mask |= SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW.0;
        }
        if matches!(self.implicit_return, Flag::Raised) {
            mask |= SEMANTIC_SUMMARY_HAS_IMPLICIT_RETURN.0;
        }
        if matches!(self.reads_zero, Flag::Raised) && matches!(self.writes_pos, Flag::Raised) {
            mask |= SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ.0;
        }
        SemanticSummaryMask(mask)
    }

    /// Record a numeric comparison against `property`.
    fn record_num(&mut self, property: SyntaxProperty, op: Comparison, num: FactInt) {
        match property {
            SyntaxProperty::BindingReads => match (op, num.0) {
                (Comparison::Equal | Comparison::AtMost, 0) | (Comparison::Less, 1) => {
                    self.reads_zero = Flag::Raised;
                }
                (Comparison::Equal, 1) => {
                    self.reads_one = Flag::Raised;
                }
                _ => {}
            },
            SyntaxProperty::BindingValueReads => {
                if matches!(
                    (op, num.0),
                    (Comparison::Equal | Comparison::AtMost, 0) | (Comparison::Less, 1)
                ) {
                    self.value_reads_zero = Flag::Raised;
                }
            }
            SyntaxProperty::BindingWrites => {
                if matches!(
                    (op, num.0),
                    (Comparison::Greater, 0..)
                        | (Comparison::AtLeast, 1..)
                        | (Comparison::Equal, 1..)
                        | (Comparison::Unequal, 0)
                ) {
                    self.writes_pos = Flag::Raised;
                }
            }
            SyntaxProperty::FlowReachable => {
                if matches!(
                    (op, num.0),
                    (Comparison::Equal | Comparison::AtMost, 0) | (Comparison::Less, 1)
                ) {
                    self.unreachable_flow = Flag::Raised;
                }
            }
            SyntaxProperty::FlowImplicitReturn => {
                if matches!(
                    (op, num.0),
                    (Comparison::Equal, 1)
                        | (Comparison::Greater, 0..)
                        | (Comparison::AtLeast, 1..)
                        | (Comparison::Unequal, 0)
                ) {
                    self.implicit_return = Flag::Raised;
                }
            }
            SyntaxProperty::ExpressionKey
            | SyntaxProperty::ExpressionPure
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericValue
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericSuffix
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::RangeStart
            | SyntaxProperty::NumericOrder
            | SyntaxProperty::RangeEnd
            | SyntaxProperty::StaticName
            | SyntaxProperty::QualifiedName
            | SyntaxProperty::NumericExact
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::StringRaw
            | SyntaxProperty::StringEscaped
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::DecorationArguments
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingId
            | SyntaxProperty::BindingKind
            | SyntaxProperty::BindingState
            | SyntaxProperty::BindingAccess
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
            | SyntaxProperty::PatternReference
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::ConstantKey => {}
        }
    }

    /// Record a byte-literal comparison against `property`.
    fn record_bytes(&mut self, property: SyntaxProperty, op: Comparison, bytes: CompilerBytes<'_>) {
        if property == SyntaxProperty::BindingState && op == Comparison::Equal {
            match ParsedEnum::<BindingState>::from(bytes.0) {
                ParsedEnum::Matched(BindingState::Unbound) => {
                    self.unbound = Flag::Raised;
                }
                ParsedEnum::Matched(BindingState::AlternativeDeclarations) => {
                    self.alt_decl = Flag::Raised;
                }
                ParsedEnum::Matched(BindingState::Builtin | BindingState::UniqueDeclaration)
                | ParsedEnum::Unknown => {}
            }
        }
    }

    /// Record all local fact tests and positive `Shadowed` edges attached directly to `shape`.
    fn record_shape_local(&mut self, shape: &CompiledShape) {
        for ft in &shape.fact_tests {
            match &ft.expected {
                CompiledFactConst::Number(num) => {
                    self.record_num(ft.property, ft.operator, FactInt(*num));
                }
                CompiledFactConst::Bytes(bytes) => {
                    self.record_bytes(ft.property, ft.operator, CompilerBytes(bytes));
                }
                CompiledFactConst::ByteSet(set)
                    if ft.operator == Comparison::In && set.len() == 1 =>
                {
                    if let Some(only) = set.first() {
                        self.record_bytes(ft.property, Comparison::Equal, CompilerBytes(only));
                    }
                }
                CompiledFactConst::ByteSet(_)
                | CompiledFactConst::BytesCi(_)
                | CompiledFactConst::ByteSetCi(_)
                | CompiledFactConst::Regex(_) => {}
            }
        }
        for edge in &shape.edges {
            if classify::pos_seal(edge.seal) == Flag::Raised
                && edge.navigation == Navigation::Shadowed
            {
                self.shadowed = Flag::Raised;
            }
        }
    }
}

/// Flip an ordered comparison when reversing `(literal op read)` to `(read op' literal)`.
const fn flip_comparison(op: Comparison) -> Comparison {
    match op {
        Comparison::Less => Comparison::Greater,
        Comparison::AtMost => Comparison::AtLeast,
        Comparison::Greater => Comparison::Less,
        Comparison::AtLeast => Comparison::AtMost,
        other @ (Comparison::Equal
        | Comparison::Unequal
        | Comparison::Matches
        | Comparison::Excludes
        | Comparison::In
        | Comparison::NotIn
        | Comparison::StartsWith
        | Comparison::NotStartsWith
        | Comparison::EndsWith
        | Comparison::NotEndsWith
        | Comparison::Glob
        | Comparison::NotGlob) => other,
    }
}

impl ConditionSemanticAcc {
    /// Record `slot` in the `reads_zero` 64-slot bitmask.
    #[inline]
    fn record_slot_read_zero(&mut self, slot: Count) {
        if slot.0 < 64 {
            self.reads_zero.0 |= 1_u64 << slot.0;
        }
    }

    /// Record `slot` in the `writes_pos` 64-slot bitmask.
    #[inline]
    fn record_slot_write_pos(&mut self, slot: Count) {
        if slot.0 < 64 {
            self.writes_pos.0 |= 1_u64 << slot.0;
        }
    }

    /// Inspect one top-level conjunctive [`CompiledCondition`] for semantic summary flags on its bound slot.
    fn record_condition(&mut self, cond: &CompiledCondition, target_slot_filter: SlotMatchFilter) {
        let op = cond.condition.comparison;
        let (slot, prop, eff_op, rhs) = match (&cond.condition.left, &cond.condition.right) {
            (MatchValue::Read(slot, MatchProperty::Fact(prop)), other) => (*slot, *prop, op, other),
            (other, MatchValue::Read(slot, MatchProperty::Fact(prop))) => {
                (*slot, *prop, flip_comparison(op), other)
            }
            _ => return,
        };
        if let SlotMatchFilter::Only(expected) = target_slot_filter
            && slot != expected
        {
            return;
        }
        let mut local = empty_semantic_flags();
        match rhs {
            MatchValue::Number(num) => local.record_num(prop, eff_op, FactInt(i64::from(*num))),
            MatchValue::Bytes(word) => {
                local.record_bytes(prop, eff_op, CompilerBytes(word.as_ref().as_bytes()));
            }
            MatchValue::ByteSet(set) if eff_op == Comparison::In && set.len() == 1 => {
                if let Some(only) = set.first() {
                    local.record_bytes(
                        prop,
                        Comparison::Equal,
                        CompilerBytes(only.as_ref().as_bytes()),
                    );
                }
            }
            MatchValue::Path(_)
            | MatchValue::ByteSet(_)
            | MatchValue::Tuple(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::StripPrefix(..)
            | MatchValue::StripSuffix(..)
            | MatchValue::Concat(..)
            | MatchValue::Lower(_)
            | MatchValue::NaturalKey(_)
            | MatchValue::CharLen(_)
            | MatchValue::CountMatches(..)
            | MatchValue::DistinctMatches(..)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_)
            | MatchValue::FirstInFile(_)
            | MatchValue::PrevInFile(_)
            | MatchValue::PriorCountInFile(_)
            | MatchValue::CountInFile(_)
            | MatchValue::Add(..)
            | MatchValue::Subtract(..) => {}
        }
        if local.reads_zero == Flag::Raised {
            self.flags.reads_zero = Flag::Raised;
            self.record_slot_read_zero(slot);
        }
        if local.reads_one == Flag::Raised {
            self.flags.reads_one = Flag::Raised;
        }
        if local.value_reads_zero == Flag::Raised {
            self.flags.value_reads_zero = Flag::Raised;
        }
        if local.writes_pos == Flag::Raised {
            self.flags.writes_pos = Flag::Raised;
            self.record_slot_write_pos(slot);
        }
        if local.unbound == Flag::Raised {
            self.flags.unbound = Flag::Raised;
        }
        if local.alt_decl == Flag::Raised {
            self.flags.alt_decl = Flag::Raised;
        }
        if local.unreachable_flow == Flag::Raised {
            self.flags.unreachable_flow = Flag::Raised;
        }
        if local.implicit_return == Flag::Raised {
            self.flags.implicit_return = Flag::Raised;
        }
    }
}

/// Extract the positive conjunctive [`SemanticSummaryMask`] required for `clause` to match.
pub(super) fn extract_required_semantic(
    root: &CompiledShape,
    conditions: &[CompiledCondition],
) -> SemanticSummaryMask {
    let mut mask = SEMANTIC_SUMMARY_EMPTY.0;
    let mut acc = ConditionSemanticAcc {
        flags: empty_semantic_flags(),
        reads_zero: SlotBitMask(0),
        writes_pos: SlotBitMask(0),
    };
    let mut stack = vec![root];
    while let Some(shape) = stack.pop() {
        let mut node_flags = empty_semantic_flags();
        node_flags.record_shape_local(shape);
        stack.extend(
            shape
                .edges
                .iter()
                .filter(|edge| classify::pos_seal(edge.seal) == Flag::Raised)
                .map(|edge| &edge.target),
        );
        mask |= node_flags.to_summary_mask().0;
        let bound_slot = match shape.capture {
            CaptureMode::Project => Some(Count(0)),
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => Some(slot),
            CaptureMode::Local => None,
        };
        if let Some(slot) = bound_slot {
            if node_flags.reads_zero == Flag::Raised {
                acc.record_slot_read_zero(slot);
            }
            if node_flags.writes_pos == Flag::Raised {
                acc.record_slot_write_pos(slot);
            }
        }
    }
    for cond in conditions {
        acc.record_condition(cond, SlotMatchFilter::Any);
    }
    // `acc.flags` may combine `reads_zero` and `writes_pos` from different slots;
    // compute `HAS_WRITE_WITHOUT_READ` strictly from same-slot intersection below.
    let mut cond_only = acc.flags;
    cond_only.writes_pos = Flag::Lowered;
    mask |= cond_only.to_summary_mask().0;
    if (acc.reads_zero.0 & acc.writes_pos.0) != 0 {
        mask |= SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ.0;
    }
    SemanticSummaryMask(mask)
}

/// Classify an emit AST-rooted `DraftClause` onto the indexed `BindingRoot` axis when eligible.
pub(super) fn classify_binding_root(draft: &DraftClause, cid: ClauseId) -> BindingRootMatch {
    if draft.root.element != MatchElement::Node
        || draft.root.kinds.is_empty()
        || matches!(
            draft.clause.extent,
            MatchExtent::Exclude(_)
                | MatchExtent::ExcludeSpan(_)
                | MatchExtent::ExcludeLine
                | MatchExtent::ExcludeBounds(..)
        )
        || !matches!(draft.clause.token_root, TokenRootPresence::NodeOnly)
        || draft.clause.needs_ancestors == Flag::Raised
        || draft.clause.root_needs_tokens == Flag::Raised
        || draft.clause.exclude_in_root == Flag::Raised
        || draft.root.requires_after == Flag::Raised
        || draft.root.requires_before == Flag::Raised
        || !draft.clause.anc_count_queries.is_empty()
    {
        return BindingRootMatch::None;
    }
    for edge in &draft.root.edges {
        if matches!(
            edge.navigation,
            Navigation::After
                | Navigation::Before
                | Navigation::Prev
                | Navigation::Prior
                | Navigation::Next
                | Navigation::Leading
        ) {
            return BindingRootMatch::None;
        }
    }
    let mut root_acc = ConditionSemanticAcc {
        flags: empty_semantic_flags(),
        reads_zero: SlotBitMask(0),
        writes_pos: SlotBitMask(0),
    };
    root_acc.flags.record_shape_local(&draft.root);
    let root_slot = match draft.root.capture {
        CaptureMode::Project => Some(Count(0)),
        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => Some(slot),
        CaptureMode::Local => None,
    };
    if let Some(slot) = root_slot {
        for cond in &draft.clause.conditions {
            root_acc.record_condition(cond, SlotMatchFilter::Only(slot));
        }
    }
    let root_flags = root_acc.flags;
    let filter = if root_flags.writes_pos == Flag::Raised && root_flags.reads_zero == Flag::Raised {
        BindingNodeFilter::WriteWithoutRead
    } else if root_flags.shadowed == Flag::Raised {
        BindingNodeFilter::Shadowed
    } else if root_flags.unbound == Flag::Raised {
        BindingNodeFilter::Unbound
    } else if root_flags.alt_decl == Flag::Raised {
        BindingNodeFilter::AlternativeDeclarations
    } else if root_flags.value_reads_zero == Flag::Raised {
        BindingNodeFilter::ZeroValueRead
    } else if root_flags.reads_zero == Flag::Raised {
        BindingNodeFilter::ZeroRead
    } else if root_flags.reads_one == Flag::Raised {
        BindingNodeFilter::SingleRead
    } else {
        return BindingRootMatch::None;
    };
    let check_first_byte = if draft.clause.first_byte == [u64::MAX; 2] {
        Flag::Lowered
    } else {
        Flag::Raised
    };
    BindingRootMatch::Matched(BindingRootClause {
        cid,
        filter,
        root_kind: RootKindCheck::from(draft.root.kinds.as_ref()),
        check_first_byte,
    })
}

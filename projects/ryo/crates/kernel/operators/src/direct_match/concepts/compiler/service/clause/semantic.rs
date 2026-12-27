//! Compile-time `SemanticSummaryMask` extraction and indexed `BindingRootClause` classification.

use super::super::super::types::DraftClause;
use super::super::classify;
use crate::direct_match::concepts::vm_ir::schema::{CompiledFactConst, CompiledFactTest};
use crate::direct_match::schema::binding_root::{BindingRootClause, RootKindCheck};
use crate::direct_match::schema::internal::{CompiledShape, TokenRootPresence};
use crate::direct_match::schema::{ClauseId, CompiledCondition};
use ryo_language::walk::concepts::syntax_stream::schema::{BindingState, ParsedEnum};
use ryo_language::walk::concepts::syntax_tree::schema::{BindingNodeFilter, SemanticSummaryMask};
use ryo_language::{Count, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, MatchElement, MatchExtent, MatchProperty, MatchValue, Navigation,
};

/// Test whether `(op, num)` requires an integer property to equal zero.
const fn is_zero_cmp(op: Comparison, num: i64) -> Flag {
    match (op, num) {
        (Comparison::Equal | Comparison::AtMost, 0) | (Comparison::Less, 1) => Flag::Raised,
        _ => Flag::Lowered,
    }
}

/// Test whether `(op, num)` requires a non-negative counter to be strictly positive.
const fn is_positive_cmp(op: Comparison, num: i64) -> Flag {
    let positive = match op {
        Comparison::Greater => num >= 0,
        Comparison::AtLeast => num >= 1,
        Comparison::Equal => num > 0,
        Comparison::Unequal => num == 0,
        Comparison::Less
        | Comparison::AtMost
        | Comparison::Matches
        | Comparison::Excludes
        | Comparison::In
        | Comparison::NotIn
        | Comparison::StartsWith
        | Comparison::NotStartsWith
        | Comparison::EndsWith
        | Comparison::NotEndsWith
        | Comparison::Glob
        | Comparison::NotGlob => false,
    };
    if positive {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Test whether `(op, num)` requires a 0/1 boolean property to be truthy (`1`).
const fn is_truthy_cmp(op: Comparison, num: i64) -> Flag {
    let truthy = match op {
        Comparison::Equal => num == 1,
        Comparison::Greater => num >= 0,
        Comparison::AtLeast => num >= 1,
        Comparison::Unequal => num == 0,
        Comparison::Less
        | Comparison::AtMost
        | Comparison::Matches
        | Comparison::Excludes
        | Comparison::In
        | Comparison::NotIn
        | Comparison::StartsWith
        | Comparison::NotStartsWith
        | Comparison::EndsWith
        | Comparison::NotEndsWith
        | Comparison::Glob
        | Comparison::NotGlob => false,
    };
    if truthy { Flag::Raised } else { Flag::Lowered }
}

/// Result of attempting to classify an emit clause onto the indexed `BindingRoot` walk axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BindingRootMatch {
    /// Clause executes through normal preorder trie dispatch.
    None,
    /// Clause executes directly through `SyntaxTreeServicePort::binding_nodes`.
    Matched(BindingRootClause),
}

/// Positive conjunctive semantic facts observed on one node or capture slot.
#[derive(Clone, Copy)]
struct NodeSemanticFlags {
    /// `BindingReads == 0` observed.
    reads_zero: Flag,
    /// `BindingReads == 1` observed.
    reads_one: Flag,
    /// `BindingValueReads == 0` observed.
    value_reads_zero: Flag,
    /// `BindingWrites > 0` observed.
    writes_pos: Flag,
    /// `BindingState == Unbound` observed.
    unbound: Flag,
    /// `BindingState == AlternativeDeclarations` observed.
    alt_decl: Flag,
    /// Positive `Navigation::Shadowed` edge observed.
    shadowed: Flag,
    /// `FlowReachable == 0` observed.
    unreachable_flow: Flag,
    /// `FlowImplicitReturn == 1` observed.
    implicit_return: Flag,
}

impl NodeSemanticFlags {
    /// Empty semantic flag set.
    const EMPTY: Self = Self {
        reads_zero: Flag::Lowered,
        reads_one: Flag::Lowered,
        value_reads_zero: Flag::Lowered,
        writes_pos: Flag::Lowered,
        unbound: Flag::Lowered,
        alt_decl: Flag::Lowered,
        shadowed: Flag::Lowered,
        unreachable_flow: Flag::Lowered,
        implicit_return: Flag::Lowered,
    };

    /// Convert observed node flags into their entailed [`SemanticSummaryMask`].
    const fn to_summary_mask(self) -> SemanticSummaryMask {
        let mut mask = SemanticSummaryMask::EMPTY;
        if matches!(self.reads_zero, Flag::Raised) {
            mask = mask.with(SemanticSummaryMask::HAS_ZERO_READ_BINDING);
        }
        if matches!(self.reads_one, Flag::Raised) {
            mask = mask.with(SemanticSummaryMask::HAS_SINGLE_READ_BINDING);
        }
        if matches!(self.value_reads_zero, Flag::Raised) {
            mask = mask.with(SemanticSummaryMask::HAS_ZERO_VALUE_READ_BINDING);
        }
        if matches!(self.unbound, Flag::Raised) {
            mask = mask.with(SemanticSummaryMask::HAS_UNBOUND_NAME);
        }
        if matches!(self.alt_decl, Flag::Raised) {
            mask = mask.with(SemanticSummaryMask::HAS_ALT_DECL_BINDING);
        }
        if matches!(self.shadowed, Flag::Raised) {
            mask = mask.with(SemanticSummaryMask::HAS_SHADOWED_BINDING);
        }
        if matches!(self.unreachable_flow, Flag::Raised) {
            mask = mask.with(SemanticSummaryMask::HAS_UNREACHABLE_FLOW);
        }
        if matches!(self.implicit_return, Flag::Raised) {
            mask = mask.with(SemanticSummaryMask::HAS_IMPLICIT_RETURN);
        }
        if matches!(self.reads_zero, Flag::Raised) && matches!(self.writes_pos, Flag::Raised) {
            mask = mask.with(SemanticSummaryMask::HAS_WRITE_WITHOUT_READ);
        }
        mask
    }

    /// Record a numeric comparison against `property`.
    fn record_num(&mut self, property: SyntaxProperty, op: Comparison, num: i64) {
        match property {
            SyntaxProperty::BindingReads => match (op, num) {
                (Comparison::Equal | Comparison::AtMost, 0) | (Comparison::Less, 1) => {
                    self.reads_zero = Flag::Raised;
                }
                (Comparison::Equal, 1) => {
                    self.reads_one = Flag::Raised;
                }
                _ => {}
            },
            SyntaxProperty::BindingValueReads => {
                if is_zero_cmp(op, num) == Flag::Raised {
                    self.value_reads_zero = Flag::Raised;
                }
            }
            SyntaxProperty::BindingWrites => {
                if is_positive_cmp(op, num) == Flag::Raised {
                    self.writes_pos = Flag::Raised;
                }
            }
            SyntaxProperty::FlowReachable => {
                if is_zero_cmp(op, num) == Flag::Raised {
                    self.unreachable_flow = Flag::Raised;
                }
            }
            SyntaxProperty::FlowImplicitReturn => {
                if is_truthy_cmp(op, num) == Flag::Raised {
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
    fn record_bytes(&mut self, property: SyntaxProperty, op: Comparison, bytes: &[u8]) {
        if property == SyntaxProperty::BindingState && op == Comparison::Equal {
            match BindingState::from_bytes(bytes) {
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

    /// Record a pushed [`CompiledFactTest`] onto `self`.
    fn record_fact_test(&mut self, ft: &CompiledFactTest) {
        match &ft.expected {
            CompiledFactConst::Number(num) => {
                self.record_num(ft.property, ft.operator, *num);
            }
            CompiledFactConst::Bytes(bytes) => {
                self.record_bytes(ft.property, ft.operator, bytes);
            }
            CompiledFactConst::ByteSet(set) if ft.operator == Comparison::In && set.len() == 1 => {
                if let Some(only) = set.first() {
                    self.record_bytes(ft.property, Comparison::Equal, only);
                }
            }
            CompiledFactConst::ByteSet(_)
            | CompiledFactConst::BytesCi(_)
            | CompiledFactConst::ByteSetCi(_)
            | CompiledFactConst::Regex(_) => {}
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

/// Record a slot-bound bit into a 64-slot bitmask.
#[inline]
fn set_slot_bit(mask: &mut u64, slot: Count) {
    if slot.0 < 64 {
        *mask |= 1_u64 << slot.0;
    }
}

/// Inspect one top-level conjunctive [`CompiledCondition`] for semantic summary flags on its bound slot.
fn record_condition_semantic(
    cond: &CompiledCondition,
    target_slot_filter: SlotMatchFilter,
    flags: &mut NodeSemanticFlags,
    slot_reads_zero: &mut u64,
    slot_writes_pos: &mut u64,
) {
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
    let mut local = NodeSemanticFlags::EMPTY;
    match rhs {
        MatchValue::Number(num) => local.record_num(prop, eff_op, i64::from(*num)),
        MatchValue::Bytes(word) => local.record_bytes(prop, eff_op, word.as_ref().as_bytes()),
        MatchValue::ByteSet(set) if eff_op == Comparison::In && set.len() == 1 => {
            if let Some(only) = set.first() {
                local.record_bytes(prop, Comparison::Equal, only.as_ref().as_bytes());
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
        flags.reads_zero = Flag::Raised;
        set_slot_bit(slot_reads_zero, slot);
    }
    if local.reads_one == Flag::Raised {
        flags.reads_one = Flag::Raised;
    }
    if local.value_reads_zero == Flag::Raised {
        flags.value_reads_zero = Flag::Raised;
    }
    if local.writes_pos == Flag::Raised {
        flags.writes_pos = Flag::Raised;
        set_slot_bit(slot_writes_pos, slot);
    }
    if local.unbound == Flag::Raised {
        flags.unbound = Flag::Raised;
    }
    if local.alt_decl == Flag::Raised {
        flags.alt_decl = Flag::Raised;
    }
    if local.unreachable_flow == Flag::Raised {
        flags.unreachable_flow = Flag::Raised;
    }
    if local.implicit_return == Flag::Raised {
        flags.implicit_return = Flag::Raised;
    }
}

/// Whether condition inspection applies to every slot or one specific root slot.
#[derive(Clone, Copy)]
enum SlotMatchFilter {
    /// Inspect all bound slots across the clause.
    Any,
    /// Inspect only the specified capture slot.
    Only(Count),
}

/// Extract the positive conjunctive [`SemanticSummaryMask`] required for `clause` to match.
pub(super) fn extract_required_semantic(
    root: &CompiledShape,
    conditions: &[CompiledCondition],
) -> SemanticSummaryMask {
    let mut mask = SemanticSummaryMask::EMPTY;
    let mut slot_reads_zero = 0_u64;
    let mut slot_writes_pos = 0_u64;
    let mut stack = vec![root];
    while let Some(shape) = stack.pop() {
        let mut node_flags = NodeSemanticFlags::EMPTY;
        for ft in &shape.fact_tests {
            node_flags.record_fact_test(ft);
        }
        for edge in &shape.edges {
            if classify::pos_seal(edge.seal) == Flag::Raised {
                if edge.navigation == Navigation::Shadowed {
                    node_flags.shadowed = Flag::Raised;
                }
                stack.push(&edge.target);
            }
        }
        mask = mask.union(node_flags.to_summary_mask());
        let bound_slot = match shape.capture {
            CaptureMode::Project => Some(Count(0)),
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => Some(slot),
            CaptureMode::Local => None,
        };
        if let Some(slot) = bound_slot {
            if node_flags.reads_zero == Flag::Raised {
                set_slot_bit(&mut slot_reads_zero, slot);
            }
            if node_flags.writes_pos == Flag::Raised {
                set_slot_bit(&mut slot_writes_pos, slot);
            }
        }
    }
    let mut cond_flags = NodeSemanticFlags::EMPTY;
    for cond in conditions {
        record_condition_semantic(
            cond,
            SlotMatchFilter::Any,
            &mut cond_flags,
            &mut slot_reads_zero,
            &mut slot_writes_pos,
        );
    }
    // `cond_flags` may combine `reads_zero` and `writes_pos` from different slots;
    // compute `HAS_WRITE_WITHOUT_READ` strictly from same-slot intersection below.
    let mut cond_only = cond_flags;
    cond_only.writes_pos = Flag::Lowered;
    mask = mask.union(cond_only.to_summary_mask());
    if (slot_reads_zero & slot_writes_pos) != 0 {
        mask = mask.with(SemanticSummaryMask::HAS_WRITE_WITHOUT_READ);
    }
    mask
}

/// Classify an emit AST-rooted `DraftClause` onto the indexed `BindingRoot` axis when eligible.
pub(crate) fn classify_binding_root(draft: &DraftClause, cid: ClauseId) -> BindingRootMatch {
    if draft.root.element != MatchElement::Node
        || draft.root.kinds.is_empty()
        || matches!(
            draft.clause.extent,
            MatchExtent::Exclude(_) | MatchExtent::ExcludeSpan(_)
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
    let mut root_flags = NodeSemanticFlags::EMPTY;
    for ft in &draft.root.fact_tests {
        root_flags.record_fact_test(ft);
    }
    for edge in &draft.root.edges {
        if classify::pos_seal(edge.seal) == Flag::Raised && edge.navigation == Navigation::Shadowed
        {
            root_flags.shadowed = Flag::Raised;
        }
    }
    let root_slot = match draft.root.capture {
        CaptureMode::Project => Some(Count(0)),
        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => Some(slot),
        CaptureMode::Local => None,
    };
    if let Some(slot) = root_slot {
        let mut ignored_r = 0_u64;
        let mut ignored_w = 0_u64;
        for cond in &draft.clause.conditions {
            record_condition_semantic(
                cond,
                SlotMatchFilter::Only(slot),
                &mut root_flags,
                &mut ignored_r,
                &mut ignored_w,
            );
        }
    }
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
        root_kind: RootKindCheck::from_kinds(&draft.root.kinds),
        check_first_byte,
    })
}

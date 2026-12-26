//! Static VM lowering analysis classify: execution strategy, token scope, dynamic needles, and fact cost ranks.

use super::super::types::{ExportCaps, FactRank, TokenScopeNeed};
use crate::direct_match::concepts::vm_ir::schema::{AxisExec, JoinAffix, JoinTarget, SlotTarget};
use crate::direct_match::schema::CompiledShape;
use ryo_language::{Count, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, EdgeKey, MatchProperty, Navigation, Seal};

pub(super) const fn resolve_axis_exec(seal: Seal, export: ExportCaps) -> AxisExec {
    match (seal, export) {
        (Seal::Absent, _) | (Seal::Count(Count(0)), _) => AxisExec::ProbeAbsent,
        (Seal::Exists | Seal::First | Seal::Last, ExportCaps::Probe) => AxisExec::ProbeExists,
        (Seal::Count(n), ExportCaps::Probe) => AxisExec::ProbeCount(n.0 as u32),
        (Seal::MoreThan(n), ExportCaps::Probe) => AxisExec::ProbeMoreThan(n.0 as u32),
        (Seal::Exists, ExportCaps::Export) => AxisExec::StreamExists,
        (Seal::First, ExportCaps::Export) => AxisExec::StreamFirst,
        (Seal::Last, ExportCaps::Export) => AxisExec::CollectLast,
        (Seal::Count(n), ExportCaps::Export) => AxisExec::CollectCount(n.0 as u32),
        (Seal::MoreThan(n), ExportCaps::Export) => AxisExec::CollectMoreThan(n.0 as u32),
    }
}

pub(super) fn token_scope_need(shape: &CompiledShape) -> TokenScopeNeed {
    if shape.uses_index == Flag::Raised
        || shape.edges.iter().any(|e| {
            matches!(
                e.navigation,
                Navigation::After
                    | Navigation::Before
                    | Navigation::Prev
                    | Navigation::Next
                    | Navigation::Leading
            )
        })
    {
        TokenScopeNeed::All
    } else if shape
        .edges
        .iter()
        .any(|e| e.navigation == Navigation::Prior)
    {
        TokenScopeNeed::SignificantOnly
    } else {
        TokenScopeNeed::Filtered
    }
}

pub(super) fn shape_has_key(shape: &CompiledShape) -> Flag {
    if shape.edges.iter().any(|e| {
        !matches!(e.key, EdgeKey::Unkeyed) || shape_has_key(&e.target) == Flag::Raised
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Find an outer slot whose exact `.text` bytes are required inside a descendant subtree via `Equal` join.
pub(super) fn find_dyn_text_needle(shape: &CompiledShape) -> SlotTarget {
    for jt in &shape.join_tests {
        if jt.operator == Comparison::Equal
            && jt.self_prop == MatchProperty::Text
            && jt.other_prop == MatchProperty::Text
            && matches!(jt.self_affix, JoinAffix::None)
            && matches!(jt.other_affix, JoinAffix::None)
            && let JoinTarget::Slot(slot) = jt.other
        {
            return SlotTarget::Slot(slot);
        }
    }
    for e in &shape.edges {
        if matches!(
            e.navigation,
            Navigation::Field(_) | Navigation::Child | Navigation::Descendant
        ) && !matches!(e.seal, Seal::Absent | Seal::Count(Count(0)))
            && let SlotTarget::Slot(slot) = find_dyn_text_needle(&e.target)
        {
            return SlotTarget::Slot(slot);
        }
    }
    SlotTarget::Absent
}

pub(super) fn shape_needs_anc(shape: &CompiledShape) -> Flag {
    if shape.edges.iter().any(|e| {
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
        ) || shape_needs_anc(&e.target) == Flag::Raised
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Order local fact tests so cheap pure-AST facts run before semantic/CFG/regex facts.
pub(super) const fn fact_cost_rank(prop: SyntaxProperty) -> FactRank {
    FactRank(match prop {
        SyntaxProperty::StaticName
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericExact
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericOrder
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
    })
}

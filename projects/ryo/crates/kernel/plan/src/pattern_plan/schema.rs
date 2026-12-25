//! Compile-time value domains and pure schema conversions for structural planning.
use super::constants as words;
use super::types::{
    CaptureMode, Comparison, EdgeKey, EmissionPolicy, MatchCondition, MatchElement, MatchPlan,
    MatchProperty, MatchValue, Navigation, OrBranches, PatternFault, PlanProfile, PolicyRequest,
    PolicyScope, Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::{KindVocabulary, SuppressionKind, SyntaxProperty};
use ryo_ryoql::pattern::types::{PathQuery, WrittenSuppression};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::HashSet;
use std::ops::ControlFlow;

/// All non-`Absent` capture slots bound anywhere inside a `StructuralMatch`.
pub(super) struct BoundSlots(pub(super) Vec<Count>);

impl From<&StructuralMatch> for BoundSlots {
    fn from(shape: &StructuralMatch) -> Self {
        let mut out = Vec::new();
        let mut stack = vec![shape];
        while let Some(current) = stack.pop() {
            match current.capture {
                CaptureMode::Project => out.push(Count(0)),
                CaptureMode::Operand(index) => out.push(index),
                CaptureMode::Local => {}
            }
            for edge in &current.edges {
                if edge.seal != Seal::Absent {
                    stack.push(&edge.target);
                }
            }
        }
        Self(out)
    }
}

/// Equality key inferred automatically from `where` for an existential `After`/`Before` edge.
///
/// Only `Seal::Exists` edges whose `owner` slot is already bound in `available_owners`
/// qualify, preventing cyclic sibling inference and preserving non-existential quantifiers.
pub(super) struct InferredEdgeKey(pub(super) EdgeKey);

impl From<(&StructuralEdge, &[MatchCondition], &HashSet<Count>)> for InferredEdgeKey {
    fn from(
        (edge, conditions, available_owners): (&StructuralEdge, &[MatchCondition], &HashSet<Count>),
    ) -> Self {
        if !matches!(edge.navigation, Navigation::After | Navigation::Before)
            || edge.seal != Seal::Exists
        {
            return Self(EdgeKey::Unkeyed);
        }
        for cond in conditions {
            if cond.comparison != Comparison::Equal {
                continue;
            }
            let (MatchValue::Read(left_slot, left_prop), MatchValue::Read(right_slot, right_prop)) =
                (&cond.left, &cond.right)
            else {
                continue;
            };
            if left_slot == right_slot
                || left_prop != right_prop
                || KeyIndexability::from(*left_prop) != KeyIndexability::Indexable
            {
                continue;
            }
            let left_in = SlotPresence::from((&edge.target, *left_slot)) == SlotPresence::Bound;
            let right_in = SlotPresence::from((&edge.target, *right_slot)) == SlotPresence::Bound;
            if left_in != right_in {
                let (sibling, owner) = if left_in {
                    (*left_slot, *right_slot)
                } else {
                    (*right_slot, *left_slot)
                };
                if available_owners.contains(&owner) {
                    return Self(EdgeKey::Equal {
                        sibling,
                        owner,
                        property: *left_prop,
                    });
                }
            }
        }
        Self(EdgeKey::Unkeyed)
    }
}

/// Non-empty operator spellings validated against `vocabulary.fixed`.
pub(super) struct CheckedOpSpellings(pub(super) Vec<WordText>);

impl TryFrom<(&KindVocabulary, &[WordText])> for CheckedOpSpellings {
    type Error = PatternFault;
    fn try_from((vocabulary, names): (&KindVocabulary, &[WordText])) -> Result<Self, Self::Error> {
        if names.is_empty() {
            return Err(PatternFault::Element);
        }
        for name in names {
            if !vocabulary
                .fixed
                .iter()
                .any(|entry| entry.as_ref() == name.as_ref())
            {
                return Err(PatternFault::Element);
            }
        }
        Ok(Self(names.to_vec()))
    }
}

/// Whether a shape or its non-`Absent` descendants bind a given capture slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SlotPresence {
    /// Slot is bound inside the shape.
    Bound,
    /// Slot is not bound inside the shape.
    Absent,
}

impl From<(&StructuralMatch, Count)> for SlotPresence {
    fn from((shape, wanted): (&StructuralMatch, Count)) -> Self {
        let here = match shape.capture {
            CaptureMode::Project => wanted == Count(0),
            CaptureMode::Operand(index) => wanted == index,
            CaptureMode::Local => false,
        };
        if here
            || shape.edges.iter().any(|edge| {
                edge.seal != Seal::Absent && Self::from((&edge.target, wanted)) == Self::Bound
            })
        {
            Self::Bound
        } else {
            Self::Absent
        }
    }
}

/// Whether every enclosing edge down to a subtree has `Seal::Exists`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EnclosingSeal {
    /// Every ancestor edge is `Seal::Exists`; pushing `where` equality into `EdgeKey` is sound.
    ExistsOnly,
    /// At least one ancestor edge is bounded (`First`, `Last`, `MoreThan`, `Count`, `Absent`).
    Bounded,
}

/// Whether a scalar property can index a sibling equality key without collection or contextual semantics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyIndexability {
    /// Eligible for exact scalar sibling key equality.
    Indexable,
    /// Not indexable as a sibling key.
    Unsupported,
}

impl From<MatchProperty> for KeyIndexability {
    fn from(property: MatchProperty) -> Self {
        match property {
            MatchProperty::Text
            | MatchProperty::Op
            | MatchProperty::Start
            | MatchProperty::End
            | MatchProperty::FieldIndex
            | MatchProperty::Fact(
                SyntaxProperty::StaticName
                | SyntaxProperty::QualifiedName
                | SyntaxProperty::BindingId
                | SyntaxProperty::ScopeId
                | SyntaxProperty::StringDecoded
                | SyntaxProperty::DecorationTarget
                | SyntaxProperty::ExpressionKey,
            ) => Self::Indexable,
            MatchProperty::File
            | MatchProperty::Line
            | MatchProperty::EndLine
            | MatchProperty::Column
            | MatchProperty::Fact(_) => Self::Unsupported,
        }
    }
}

/// Upper bound on rows emitted by a lowered structural subtree for one matched owner element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowCardinality {
    /// Produces at most one binding row per matched element.
    AtMostOne,
    /// May produce multiple binding rows per matched element.
    Unbounded,
}

/// Count descendant and range-sibling scans bottom up after all definitions have been expanded.
pub(super) struct DescendantScans {
    /// Total descendant scans inside this subtree.
    descendants: Count,
    /// Total `After` / `Before` range-sibling scans inside this subtree.
    range_siblings: Count,
    /// Whether matching this shape can emit multiple capture rows for a single matched element.
    cardinality: RowCardinality,
    /// Whether this shape or any non-`Absent` descendant binds a capture slot.
    has_capture: usize,
}

impl TryFrom<(&StructuralMatch, &KindVocabulary)> for DescendantScans {
    type Error = PatternFault;
    fn try_from(
        (shape, vocabulary): (&StructuralMatch, &KindVocabulary),
    ) -> Result<Self, Self::Error> {
        let mut descendants = 0_usize;
        let mut range_siblings = 0_usize;
        let mut direct_multi_row_siblings = 0_usize;
        let has_regex_capture = shape
            .tests
            .iter()
            .any(|test| matches!(test, StructuralTest::Capture(_)));
        let mut cardinality = if has_regex_capture {
            RowCardinality::Unbounded
        } else {
            RowCardinality::AtMostOne
        };
        let mut has_capture = usize::from(shape.capture != CaptureMode::Local);
        for edge in &shape.edges {
            let child = Self::try_from((&edge.target, vocabulary))?;
            let nested = usize::from(child.descendants);
            let nested_sibs = usize::from(child.range_siblings);
            if edge.navigation == Navigation::Ancestor && (nested > 0 || nested_sibs > 0) {
                if nested > 1 || nested_sibs > 0 {
                    return Err(PatternFault::Element);
                }
                if edge.target.kinds.is_empty() && !vocabulary.roots.is_empty() {
                    return Err(PatternFault::Element);
                }
                for kind in &edge.target.kinds {
                    let word = vocabulary
                        .kinds
                        .get(usize::from(u16::from(*kind)))
                        .ok_or(PatternFault::Element)?;
                    if vocabulary.roots.contains(word) {
                        return Err(PatternFault::Element);
                    }
                }
            }
            let edge_unbounded = edge.seal != Seal::Absent
                && (child.cardinality == RowCardinality::Unbounded
                    || (matches!(edge.seal, Seal::Exists | Seal::MoreThan(_))
                        && child.has_capture > 0));
            let is_range_sib = matches!(edge.navigation, Navigation::After | Navigation::Before);
            // Compile-time perf rail: forbid nested range-sibling scans, sibling x descendant scans,
            // and paired potentially multi-row (Cartesian) range-sibling scans on the same owner.
            if is_range_sib && (nested_sibs > 0 || nested > 0) {
                return Err(PatternFault::Element);
            }
            if is_range_sib
                && (matches!(edge.seal, Seal::Exists | Seal::MoreThan(_)) || edge_unbounded)
            {
                direct_multi_row_siblings += 1;
                if direct_multi_row_siblings > 1 {
                    return Err(PatternFault::Element);
                }
            }
            if edge.seal != Seal::Absent {
                has_capture += child.has_capture;
                if edge_unbounded {
                    cardinality = RowCardinality::Unbounded;
                }
            }
            descendants += nested + usize::from(edge.navigation == Navigation::Descendant);
            range_siblings += nested_sibs + usize::from(is_range_sib);
        }
        Ok(Self {
            descendants: descendants.into(),
            range_siblings: range_siblings.into(),
            cardinality,
            has_capture,
        })
    }
}

/// Scalar domains are checked before visiting any file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScalarDomain {
    /// Structural compatibility has no ordering or textual representation.
    Expression,
    /// Borrowed source bytes.
    Text,
    /// Integer coordinates and arithmetic.
    Number,
}

impl From<&MatchValue> for ScalarDomain {
    fn from(value: &MatchValue) -> Self {
        match value {
            MatchValue::Read(_, MatchProperty::Fact(SyntaxProperty::ExpressionKey)) => {
                ScalarDomain::Expression
            }
            MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::Read(
                _,
                MatchProperty::Text
                | MatchProperty::Op
                | MatchProperty::File
                | MatchProperty::Fact(
                    SyntaxProperty::NumericOrder
                    | SyntaxProperty::NumericDigits
                    | SyntaxProperty::NumericSuffix
                    | SyntaxProperty::StringDecoded
                    | SyntaxProperty::StaticName
                    | SyntaxProperty::QualifiedName
                    | SyntaxProperty::DecorationTarget
                    | SyntaxProperty::DecorationItem
                    | SyntaxProperty::BindingKind
                    | SyntaxProperty::BindingState
                    | SyntaxProperty::BindingAccess
                    | SyntaxProperty::PatternStatus
                    | SyntaxProperty::PatternFlags
                    | SyntaxProperty::PatternCharacter
                    | SyntaxProperty::BindingTarget
                    | SyntaxProperty::PatternReference
                    | SyntaxProperty::PatternIssue
                    | SyntaxProperty::PatternSequence
                    | SyntaxProperty::BindingDeclaration
                    | SyntaxProperty::PatternClass
                    | SyntaxProperty::DecorationArguments,
                ),
            )
            | MatchValue::Between(_, _)
            | MatchValue::StripSuffix(_, _)
            | MatchValue::StripPrefix(_, _) => ScalarDomain::Text,
            MatchValue::BitLength(..)
            | MatchValue::CharLen(..)
            | MatchValue::SameSet(..)
            | MatchValue::Path(_)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_)
            | MatchValue::Number(_)
            | MatchValue::Read(_, _)
            | MatchValue::Add(_, _)
            | MatchValue::Subtract(_, _) => ScalarDomain::Number,
        }
    }
}

/// Closed grammar or catalog column resolved from a surface property word.
pub(super) struct BoundProperty(pub(super) MatchProperty);

impl TryFrom<&WordText> for BoundProperty {
    type Error = PatternFault;
    fn try_from(word: &WordText) -> Result<Self, Self::Error> {
        Ok(Self(match word.as_ref() {
            words::TEXT | words::SOURCE => MatchProperty::Text,
            words::LINE | words::START_LINE => MatchProperty::Line,
            words::END_LINE => MatchProperty::EndLine,
            words::START => MatchProperty::Start,
            words::END => MatchProperty::End,
            words::COLUMN => MatchProperty::Column,
            words::FIELD_INDEX => MatchProperty::FieldIndex,
            words::EXPRESSION_KEY => MatchProperty::Fact(SyntaxProperty::ExpressionKey),
            words::EXPRESSION_PURE => MatchProperty::Fact(SyntaxProperty::ExpressionPure),
            words::NUMERIC_RADIX => MatchProperty::Fact(SyntaxProperty::NumericRadix),
            words::NUMERIC_VALUE => MatchProperty::Fact(SyntaxProperty::NumericValue),
            words::NUMERIC_DIGITS => MatchProperty::Fact(SyntaxProperty::NumericDigits),
            words::NUMERIC_SUFFIX => MatchProperty::Fact(SyntaxProperty::NumericSuffix),
            words::NUMERIC_FLOAT => MatchProperty::Fact(SyntaxProperty::NumericFloat),
            words::NUMERIC_INTEGER_GROUP => {
                MatchProperty::Fact(SyntaxProperty::NumericIntegerGroup)
            }
            words::NUMERIC_FRACTION_GROUP => {
                MatchProperty::Fact(SyntaxProperty::NumericFractionGroup)
            }
            words::NUMERIC_INTEGER_LENGTH => {
                MatchProperty::Fact(SyntaxProperty::NumericIntegerLength)
            }
            words::NUMERIC_FRACTION_LENGTH => {
                MatchProperty::Fact(SyntaxProperty::NumericFractionLength)
            }
            words::RANGE_END => MatchProperty::Fact(SyntaxProperty::RangeEnd),
            words::NUMERIC_ORDER => MatchProperty::Fact(SyntaxProperty::NumericOrder),
            words::RANGE_START => MatchProperty::Fact(SyntaxProperty::RangeStart),
            words::NUMERIC_WIDTH => MatchProperty::Fact(SyntaxProperty::NumericWidth),
            words::STATIC_NAME => MatchProperty::Fact(SyntaxProperty::StaticName),
            words::QUALIFIED_NAME => MatchProperty::Fact(SyntaxProperty::QualifiedName),
            words::NUMERIC_EXACT => MatchProperty::Fact(SyntaxProperty::NumericExact),
            words::STRING_DECODED => MatchProperty::Fact(SyntaxProperty::StringDecoded),
            words::STRING_RAW => MatchProperty::Fact(SyntaxProperty::StringRaw),
            words::STRING_ESCAPED => MatchProperty::Fact(SyntaxProperty::StringEscaped),
            words::FILE => MatchProperty::File,
            words::OP => MatchProperty::Op,
            words::BINDING_ID => MatchProperty::Fact(SyntaxProperty::BindingId),
            words::BINDING_KIND => MatchProperty::Fact(SyntaxProperty::BindingKind),
            words::BINDING_STATE => MatchProperty::Fact(SyntaxProperty::BindingState),
            words::BINDING_ACCESS => MatchProperty::Fact(SyntaxProperty::BindingAccess),
            words::BINDING_READS => MatchProperty::Fact(SyntaxProperty::BindingReads),
            words::BINDING_WRITES => MatchProperty::Fact(SyntaxProperty::BindingWrites),
            words::SCOPE_ID => MatchProperty::Fact(SyntaxProperty::ScopeId),
            words::FLOW_REACHABLE => MatchProperty::Fact(SyntaxProperty::FlowReachable),
            words::FLOW_IMPLICIT_RETURN => MatchProperty::Fact(SyntaxProperty::FlowImplicitReturn),
            words::PATTERN_STATUS => MatchProperty::Fact(SyntaxProperty::PatternStatus),
            words::PATTERN_FLAGS => MatchProperty::Fact(SyntaxProperty::PatternFlags),
            words::PATTERN_CHARACTER => MatchProperty::Fact(SyntaxProperty::PatternCharacter),
            words::PATTERN_CLASS => MatchProperty::Fact(SyntaxProperty::PatternClass),
            words::BINDING_DEPTH => MatchProperty::Fact(SyntaxProperty::BindingDepth),
            words::BINDING_VALUE_READS => MatchProperty::Fact(SyntaxProperty::BindingValueReads),
            words::BINDING_DECLARATION => MatchProperty::Fact(SyntaxProperty::BindingDeclaration),
            words::PATTERN_SEQUENCE => MatchProperty::Fact(SyntaxProperty::PatternSequence),
            words::PATTERN_ISSUE => MatchProperty::Fact(SyntaxProperty::PatternIssue),
            words::PATTERN_REFERENCE => MatchProperty::Fact(SyntaxProperty::PatternReference),
            words::BINDING_TARGET => MatchProperty::Fact(SyntaxProperty::BindingTarget),
            words::DECORATION_ITEM => MatchProperty::Fact(SyntaxProperty::DecorationItem),
            words::DECORATION_TARGET => MatchProperty::Fact(SyntaxProperty::DecorationTarget),
            words::DECORATION_ARGUMENTS => MatchProperty::Fact(SyntaxProperty::DecorationArguments),
            _ => return Err(PatternFault::Element),
        }))
    }
}

/// Element class of a captured slot inside a lowered `StructuralMatch`.
struct BindingElement(ControlFlow<MatchElement>);

impl From<(&StructuralMatch, Count)> for BindingElement {
    fn from((shape, slot): (&StructuralMatch, Count)) -> Self {
        let mode = if slot == Count(0) {
            CaptureMode::Project
        } else {
            CaptureMode::Operand(slot)
        };
        if shape.capture == mode {
            Self(ControlFlow::Break(shape.element))
        } else {
            Self(
                shape
                    .edges
                    .iter()
                    .try_for_each(|edge| Self::from((&edge.target, slot)).0),
            )
        }
    }
}

/// Proof that a regex comparison only targets lexical tokens or bounded string facts.
pub(super) struct CheckedRegexGuard;

impl TryFrom<(&StructuralMatch, &MatchCondition)> for CheckedRegexGuard {
    type Error = PatternFault;
    fn try_from((root, guard): (&StructuralMatch, &MatchCondition)) -> Result<Self, Self::Error> {
        if !matches!(guard.comparison, Comparison::Matches | Comparison::Excludes) {
            return Ok(Self);
        }
        let allowed_fact = matches!(
            &guard.left,
            MatchValue::Between(_, _)
                | MatchValue::Read(
                    _,
                    MatchProperty::File
                        | MatchProperty::Fact(
                            SyntaxProperty::StringDecoded
                                | SyntaxProperty::StaticName
                                | SyntaxProperty::QualifiedName
                                | SyntaxProperty::BindingTarget
                                | SyntaxProperty::PatternFlags
                                | SyntaxProperty::PatternCharacter
                                | SyntaxProperty::DecorationItem
                                | SyntaxProperty::DecorationTarget
                                | SyntaxProperty::NumericDigits
                                | SyntaxProperty::NumericSuffix,
                        ),
                )
        );
        let allowed_token = matches!(
            &guard.left,
            MatchValue::Read(slot, MatchProperty::Text)
                if BindingElement::from((root, *slot)).0 == ControlFlow::Break(MatchElement::Token)
        );
        if allowed_fact || allowed_token {
            Ok(Self)
        } else {
            Err(PatternFault::Element)
        }
    }
}

/// Proof that every kind and operator in a flow `PathQuery` exists in `vocabulary`.
pub(super) struct CheckedPathQuery;

impl TryFrom<(&PathQuery, &KindVocabulary, Count)> for CheckedPathQuery {
    type Error = PatternFault;
    fn try_from(
        (query, vocabulary, node_count): (&PathQuery, &KindVocabulary, Count),
    ) -> Result<Self, Self::Error> {
        let node = |name: &WordText| {
            let index = vocabulary
                .kinds
                .iter()
                .position(|word| word.as_ref() == name.as_ref())
                .ok_or_else(|| PatternFault::Kind(name.clone()))?;
            if index >= usize::from(node_count) {
                return Err(PatternFault::Element);
            }
            Ok(())
        };
        let operator = |name: &WordText| {
            if vocabulary
                .fixed
                .iter()
                .any(|word| word.as_ref() == name.as_ref())
            {
                Ok(())
            } else {
                Err(PatternFault::Element)
            }
        };
        match query {
            PathQuery::Void => {}
            PathQuery::Before(targets, parent, child) => {
                targets.iter().chain([parent, child]).try_for_each(node)?;
            }
            PathQuery::Count(_, selectors) => {
                for path in selectors {
                    path.kinds.iter().try_for_each(node)?;
                    path.operators.values().try_for_each(operator)?;
                }
            }
        }
        Ok(Self)
    }
}

/// Proof that a `where (... or ...)` group contains only scalar predicates (no windows, flow paths, or multi-item collections).
pub(super) struct CheckedOrGroup;

impl TryFrom<&OrBranches> for CheckedOrGroup {
    type Error = PatternFault;
    fn try_from(group: &OrBranches) -> Result<Self, Self::Error> {
        let mut stack = Vec::new();
        for branch in &group.0 {
            for cond in branch {
                stack.push(&cond.left);
                stack.push(&cond.right);
            }
        }
        while let Some(value) = stack.pop() {
            match value {
                MatchValue::Maximum(_)
                | MatchValue::DistinctCount(_)
                | MatchValue::SameSet(_, _)
                | MatchValue::Path(_) => {
                    return Err(PatternFault::Element);
                }
                MatchValue::Read(
                    _,
                    MatchProperty::Fact(
                        SyntaxProperty::FlowPath
                        | SyntaxProperty::PatternCharacter
                        | SyntaxProperty::PatternSequence
                        | SyntaxProperty::PatternReference
                        | SyntaxProperty::PatternIssue
                        | SyntaxProperty::PatternClass
                        | SyntaxProperty::BindingDeclaration
                        | SyntaxProperty::BindingTarget
                        | SyntaxProperty::DecorationItem
                        | SyntaxProperty::DecorationTarget
                        | SyntaxProperty::DecorationArguments,
                    ),
                ) => return Err(PatternFault::Element),
                MatchValue::Add(lhs, rhs) | MatchValue::Subtract(lhs, rhs) => {
                    stack.push(lhs);
                    stack.push(rhs);
                }
                MatchValue::BitLength(src, base) => {
                    stack.push(src);
                    stack.push(base);
                }
                MatchValue::StripPrefix(src, _)
                | MatchValue::StripSuffix(src, _)
                | MatchValue::CharLen(src) => {
                    stack.push(src);
                }
                MatchValue::Read(_, _)
                | MatchValue::Bytes(_)
                | MatchValue::ByteSet(_)
                | MatchValue::Number(_)
                | MatchValue::Between(_, _) => {}
            }
        }
        Ok(Self)
    }
}

/// Emission policy lowered from surface suppression syntax.
pub(super) struct BoundSuppression(pub(super) EmissionPolicy);

impl TryFrom<(&WrittenSuppression, PolicyScope)> for BoundSuppression {
    type Error = PatternFault;
    fn try_from(
        (suppression, owner): (&WrittenSuppression, PolicyScope),
    ) -> Result<Self, Self::Error> {
        Ok(Self(match suppression {
            WrittenSuppression::Unconditional => EmissionPolicy::Unconditional,
            WrittenSuppression::Comments {
                rule,
                directive,
                entry,
            } => EmissionPolicy::Comments {
                rule: rule.clone(),
                directive: directive.clone(),
                entry: entry.clone(),
            },
            WrittenSuppression::Call(call) => EmissionPolicy::Suppress(PolicyRequest {
                kind: match call.name.as_ref() {
                    words::ATTRIBUTES => SuppressionKind::Attributes,
                    _ => return Err(PatternFault::Suppression(call.name.clone())),
                },
                argument: call.argument.clone(),
                owner,
            }),
        }))
    }
}

/// Structural edge/test counts rolled up from one `StructuralMatch` tree.
struct ShapeProfile(PlanProfile);

impl From<&StructuralMatch> for ShapeProfile {
    fn from(root: &StructuralMatch) -> Self {
        let mut out = PlanProfile::default();
        let mut shapes = vec![root];
        while let Some(shape) = shapes.pop() {
            for test in &shape.tests {
                if matches!(
                    test,
                    StructuralTest::Matches(_)
                        | StructuralTest::Excludes(_)
                        | StructuralTest::Capture(_)
                ) {
                    out.regex_predicates.0 += 1;
                }
            }
            for edge in &shape.edges {
                match edge.navigation {
                    Navigation::Descendant => out.descendant_edges.0 += 1,
                    Navigation::Ancestor | Navigation::Nearest => out.ancestor_edges.0 += 1,
                    Navigation::After | Navigation::Before => {
                        if edge.key == EdgeKey::Unkeyed {
                            out.unkeyed_sibling_edges.0 += 1;
                        } else {
                            out.keyed_sibling_edges.0 += 1;
                        }
                    }
                    Navigation::Prev
                    | Navigation::Prior
                    | Navigation::Next
                    | Navigation::Leading => out.token_edges.0 += 1,
                    Navigation::Field(_) | Navigation::Child | Navigation::Parent => {
                        if edge.target.element != MatchElement::Node {
                            out.token_edges.0 += 1;
                        }
                    }
                }
                shapes.push(&edge.target);
            }
        }
        Self(out)
    }
}

/// Condition-level semantic/flow/window/regex flags for one `MatchCondition`.
struct ConditionProfile {
    /// Whether the condition reads semantic, binding, scope, or qualified facts.
    semantic: usize,
    /// Whether the condition reads control-flow facts or path reachability.
    flow: usize,
    /// Whether the condition reads a window aggregate.
    window: usize,
    /// Whether the condition compares via regex.
    regex: usize,
}

impl From<&MatchCondition> for ConditionProfile {
    fn from(cond: &MatchCondition) -> Self {
        let regex = usize::from(matches!(
            cond.comparison,
            Comparison::Matches | Comparison::Excludes
        ));
        let mut stack = vec![&cond.left, &cond.right];
        let mut semantic = 0_usize;
        let mut flow = 0_usize;
        let mut window = 0_usize;
        while let Some(val) = stack.pop() {
            match val {
                MatchValue::Path(_) => flow = 1,
                MatchValue::Maximum(_) | MatchValue::DistinctCount(_) | MatchValue::SameSet(..) => {
                    window = 1;
                }
                MatchValue::Read(_, MatchProperty::Fact(prop)) => match prop {
                    SyntaxProperty::FlowPath
                    | SyntaxProperty::FlowReachable
                    | SyntaxProperty::FlowImplicitReturn => flow = 1,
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
                    | SyntaxProperty::ScopeId => semantic = 1,
                    SyntaxProperty::StaticName
                    | SyntaxProperty::ExpressionPure
                    | SyntaxProperty::ExpressionKey
                    | SyntaxProperty::StringDecoded
                    | SyntaxProperty::StringRaw
                    | SyntaxProperty::StringEscaped
                    | SyntaxProperty::NumericValue
                    | SyntaxProperty::NumericFloat
                    | SyntaxProperty::NumericRadix
                    | SyntaxProperty::NumericDigits
                    | SyntaxProperty::NumericSuffix
                    | SyntaxProperty::NumericWidth
                    | SyntaxProperty::NumericExact
                    | SyntaxProperty::NumericOrder
                    | SyntaxProperty::NumericIntegerGroup
                    | SyntaxProperty::NumericFractionGroup
                    | SyntaxProperty::NumericIntegerLength
                    | SyntaxProperty::NumericFractionLength
                    | SyntaxProperty::RangeStart
                    | SyntaxProperty::RangeEnd
                    | SyntaxProperty::DecorationTarget
                    | SyntaxProperty::DecorationArguments
                    | SyntaxProperty::DecorationItem
                    | SyntaxProperty::PatternStatus
                    | SyntaxProperty::PatternFlags
                    | SyntaxProperty::PatternCharacter
                    | SyntaxProperty::PatternClass
                    | SyntaxProperty::PatternReference
                    | SyntaxProperty::PatternSequence
                    | SyntaxProperty::PatternIssue => {}
                },
                MatchValue::Add(lhs, rhs) | MatchValue::Subtract(lhs, rhs) => {
                    stack.push(lhs);
                    stack.push(rhs);
                }
                MatchValue::BitLength(src, base) => {
                    stack.push(src);
                    stack.push(base);
                }
                MatchValue::StripPrefix(src, _)
                | MatchValue::StripSuffix(src, _)
                | MatchValue::CharLen(src) => {
                    stack.push(src);
                }
                MatchValue::Read(_, _)
                | MatchValue::Bytes(_)
                | MatchValue::ByteSet(_)
                | MatchValue::Number(_)
                | MatchValue::Between(_, _) => {}
            }
        }
        Self {
            semantic,
            flow,
            window,
            regex,
        }
    }
}

impl From<&MatchPlan> for PlanProfile {
    fn from(plan: &MatchPlan) -> Self {
        let mut out = Self::default();
        for clause in std::iter::once(&plan.first).chain(&plan.alternatives) {
            out.clauses.0 += 1;
            if clause.root.element != MatchElement::Node {
                out.token_root_clauses.0 += 1;
            }
            out.or_groups.0 += clause.or_groups.len();
            let ShapeProfile(shape) = ShapeProfile::from(&clause.root);
            out.descendant_edges.0 += shape.descendant_edges.0;
            out.ancestor_edges.0 += shape.ancestor_edges.0;
            out.unkeyed_sibling_edges.0 += shape.unkeyed_sibling_edges.0;
            out.keyed_sibling_edges.0 += shape.keyed_sibling_edges.0;
            out.token_edges.0 += shape.token_edges.0;
            out.regex_predicates.0 += shape.regex_predicates.0;

            let all_conds = clause.conditions.iter().chain(
                clause
                    .or_groups
                    .iter()
                    .flat_map(|group| group.0.iter().flat_map(|branch| branch.iter())),
            );
            for cond in all_conds {
                let cp = ConditionProfile::from(cond);
                out.semantic_conditions.0 += cp.semantic;
                out.flow_conditions.0 += cp.flow;
                out.window_conditions.0 += cp.window;
                out.regex_predicates.0 += cp.regex;
            }
        }
        out
    }
}

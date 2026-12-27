//! Compile-time value domains and pure schema conversions for structural planning.
mod guards;
mod scans;

pub(crate) use self::scans::DescendantScans;
use super::constants as words;
use super::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, MatchCondition, MatchElement,
    MatchProperty, MatchValue, Navigation, OrBranches, PatternFault, PolicyRequest, PolicyScope,
    Seal, Series, StructuralEdge, StructuralMatch,
};
use rustc_hash::FxHashSet;
use ryo_relations::description::types::{KindVocabulary, SuppressionKind, SyntaxProperty};
use ryo_ryoql::pattern::types::WrittenSuppression;
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;

/// Whether a scalar expression reads `MatchProperty::FieldIndex` from a slot bound inside `target`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TargetFieldIndexUse {
    /// Expression reads `FieldIndex` from a slot bound inside `target`.
    Reads,
    /// Expression does not read `FieldIndex` from `target`.
    Unused,
}

/// Collect all capture slots bound inside `shape` or its non-`Absent` descendants in one pass.
fn collect_bound_slots(shape: &StructuralMatch) -> FxHashSet<Count> {
    let mut bound = FxHashSet::default();
    let mut stack = vec![shape];
    while let Some(current) = stack.pop() {
        match current.capture {
            CaptureMode::Project => {
                bound.extend([Count(0)]);
            }
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => {
                bound.extend([slot]);
            }
            CaptureMode::Local => {}
        }
        stack.extend(
            current
                .edges
                .iter()
                .filter(|edge| !matches!(edge.seal, Seal::Absent | Seal::Count(Count(0))))
                .map(|edge| &edge.target),
        );
    }
    bound
}

/// Inspect `val` iteratively for `MatchProperty::FieldIndex` reads on slots in `target_slots`.
fn value_reads_target_field_index(
    target_slots: &FxHashSet<Count>,
    val: &MatchValue,
) -> TargetFieldIndexUse {
    let mut stack = vec![val];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::Read(slot, MatchProperty::FieldIndex) if target_slots.contains(slot) => {
                return TargetFieldIndexUse::Reads;
            }
            MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs)
            | MatchValue::Concat(lhs, rhs) => {
                stack.push(lhs);
                stack.push(rhs);
            }
            MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::CountMatches(inner, _)
            | MatchValue::DistinctMatches(inner, _)
            | MatchValue::FirstInFile(inner)
            | MatchValue::PrevInFile(inner)
            | MatchValue::PriorCountInFile(inner)
            | MatchValue::CountInFile(inner)
            | MatchValue::Maximum(Series::Value(inner))
            | MatchValue::DistinctCount(Series::Value(inner)) => stack.push(inner),
            MatchValue::Tuple(items) => stack.extend(items.iter()),
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_) => {}
        }
    }
    TargetFieldIndexUse::Unused
}

/// Equality key inferred automatically from `where` for existential `After`/`Before`,
/// multi-valued `Field`/`Child`, and node-only `Descendant` edges.
///
/// Only `Seal::Exists` edges whose `owner` slot is already bound in `available_owners`
/// qualify, preventing cyclic sibling inference and preserving non-existential quantifiers.
pub(super) struct InferredEdgeKey(pub(super) EdgeKey);

impl From<(&StructuralEdge, &[MatchCondition], &FxHashSet<Count>)> for InferredEdgeKey {
    fn from(
        (edge, conditions, available_owner_set): (
            &StructuralEdge,
            &[MatchCondition],
            &FxHashSet<Count>,
        ),
    ) -> Self {
        if edge.seal != Seal::Exists {
            return Self(EdgeKey::Unkeyed);
        }
        let is_descendant = edge.navigation == Navigation::Descendant;
        let is_direct_child_or_field =
            matches!(edge.navigation, Navigation::Field(_) | Navigation::Child)
                && matches!(edge.through, EdgePath::Direct)
                && edge.target.element == MatchElement::Node;
        let eligible_nav = matches!(edge.navigation, Navigation::After | Navigation::Before)
            || (is_descendant && edge.target.element == MatchElement::Node)
            || is_direct_child_or_field;
        if !eligible_nav {
            return Self(EdgeKey::Unkeyed);
        }
        let target_slot_set = collect_bound_slots(&edge.target);
        if target_slot_set.is_empty() {
            return Self(EdgeKey::Unkeyed);
        }
        if is_direct_child_or_field
            && conditions.iter().any(|cond| {
                value_reads_target_field_index(&target_slot_set, &cond.left)
                    == TargetFieldIndexUse::Reads
                    || value_reads_target_field_index(&target_slot_set, &cond.right)
                        == TargetFieldIndexUse::Reads
            })
        {
            return Self(EdgeKey::Unkeyed);
        }
        let mut fallback_nested = EdgeKey::Unkeyed;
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
                || (is_descendant && *left_prop == MatchProperty::FieldIndex)
            {
                continue;
            }
            let left_in = match target_slot_set.get(left_slot) {
                Some(_) => SlotPresence::Bound,
                None => SlotPresence::Absent,
            };
            let right_in = match target_slot_set.get(right_slot) {
                Some(_) => SlotPresence::Bound,
                None => SlotPresence::Absent,
            };
            if left_in != right_in {
                let (sibling, owner) = if left_in == SlotPresence::Bound {
                    (*left_slot, *right_slot)
                } else {
                    (*right_slot, *left_slot)
                };
                if available_owner_set.get(&owner).is_some() {
                    let candidate = EdgeKey::Equal {
                        sibling,
                        owner,
                        property: *left_prop,
                    };
                    let is_root = match edge.target.capture {
                        CaptureMode::Project => sibling == Count(0),
                        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => sibling == slot,
                        CaptureMode::Local => false,
                    };
                    if is_root {
                        return Self(candidate);
                    }
                    if fallback_nested == EdgeKey::Unkeyed {
                        fallback_nested = candidate;
                    }
                }
            }
        }
        Self(fallback_nested)
    }
}

/// Non-empty operator spellings validated against `vocabulary.fixed`.
pub(super) struct CheckedOpSpellings(pub(super) Vec<WordText>);

/// Presence of a string key inside a pre-indexed `FxHashSet`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SetLookup {
    /// Key is present in the set.
    Present,
    /// Key is absent from the set.
    Absent,
}

/// Perform O(1) membership lookup in a pre-built `FxHashSet<&str>`.
fn lookup_word_set(set: &FxHashSet<&str>, key: &str) -> SetLookup {
    if set.contains(key) {
        SetLookup::Present
    } else {
        SetLookup::Absent
    }
}

impl TryFrom<(&KindVocabulary, &[WordText])> for CheckedOpSpellings {
    type Error = PatternFault;
    fn try_from((vocabulary, names): (&KindVocabulary, &[WordText])) -> Result<Self, Self::Error> {
        if names.is_empty() {
            return Err(PatternFault::Element);
        }
        let fixed_set: FxHashSet<&str> = vocabulary.fixed.iter().map(AsRef::as_ref).collect();
        for name in names {
            if lookup_word_set(&fixed_set, name.as_ref()) == SetLookup::Absent {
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
        let matches = |cap: CaptureMode| match cap {
            CaptureMode::Project => wanted == Count(0),
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => slot == wanted,
            CaptureMode::Local => false,
        };
        if matches(shape.capture) {
            return Self::Bound;
        }
        let mut stack: Vec<&StructuralMatch> = shape
            .edges
            .iter()
            .filter(|edge| !matches!(edge.seal, Seal::Absent | Seal::Count(Count(0))))
            .map(|edge| &edge.target)
            .collect();
        while let Some(current) = stack.pop() {
            if matches(current.capture) {
                return Self::Bound;
            }
            stack.extend(
                current
                    .edges
                    .iter()
                    .filter(|edge| !matches!(edge.seal, Seal::Absent | Seal::Count(Count(0))))
                    .map(|edge| &edge.target),
            );
        }
        Self::Absent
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
                | SyntaxProperty::ExpressionKey
                | SyntaxProperty::NumericOrder
                | SyntaxProperty::ConstantKey,
            ) => Self::Indexable,
            MatchProperty::File
            | MatchProperty::FileLines
            | MatchProperty::FileExecutable
            | MatchProperty::FileModule
            | MatchProperty::FileReadable
            | MatchProperty::Line
            | MatchProperty::EndLine
            | MatchProperty::Column
            | MatchProperty::Fact(_) => Self::Unsupported,
        }
    }
}

/// Scalar domains are checked before visiting any file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScalarDomain {
    /// Structural compatibility has no ordering or textual representation.
    Expression,
    /// Borrowed source bytes.
    Text,
    /// Integer coordinates and arithmetic.
    Number,
    /// Fixed-arity tuple of scalar values.
    Tuple(Count),
}

impl From<&MatchValue> for ScalarDomain {
    fn from(value: &MatchValue) -> Self {
        let mut current = value;
        loop {
            match current {
                MatchValue::Read(_, MatchProperty::Fact(SyntaxProperty::ExpressionKey)) => {
                    return ScalarDomain::Expression;
                }
                MatchValue::Bytes(_)
                | MatchValue::ByteSet(_)
                | MatchValue::Read(
                    _,
                    MatchProperty::Text
                    | MatchProperty::Op
                    | MatchProperty::File
                    | MatchProperty::FileModule
                    | MatchProperty::Fact(
                        SyntaxProperty::NumericOrder
                        | SyntaxProperty::ConstantKey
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
                | MatchValue::LeadingGap(_)
                | MatchValue::TrailingGap(_)
                | MatchValue::StripSuffix(_, _)
                | MatchValue::StripPrefix(_, _)
                | MatchValue::Concat(_, _)
                | MatchValue::Lower(_)
                | MatchValue::NaturalKey(_) => return ScalarDomain::Text,
                MatchValue::Tuple(items) => return ScalarDomain::Tuple(Count(items.len())),
                MatchValue::TupleSet(rows) => {
                    return ScalarDomain::Tuple(Count(rows.first().map_or(0, Vec::len)));
                }
                MatchValue::FirstInFile(inner) | MatchValue::PrevInFile(inner) => {
                    current = inner.as_ref();
                }
                MatchValue::Maximum(series) => match series {
                    Series::Value(expr) => current = expr.as_ref(),
                    Series::Start(_)
                    | Series::Column(..)
                    | Series::Difference(..)
                    | Series::PriorMax(..) => return ScalarDomain::Number,
                },
                MatchValue::CharLen(..)
                | MatchValue::CountMatches(..)
                | MatchValue::DistinctMatches(..)
                | MatchValue::AncestorCount(..)
                | MatchValue::ChildCount(..)
                | MatchValue::Path(_)
                | MatchValue::DistinctCount(_)
                | MatchValue::PriorCountInFile(_)
                | MatchValue::CountInFile(_)
                | MatchValue::Number(_)
                | MatchValue::Read(_, _)
                | MatchValue::Add(_, _)
                | MatchValue::Subtract(_, _) => return ScalarDomain::Number,
            }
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
            words::CONSTANT_KEY => MatchProperty::Fact(SyntaxProperty::ConstantKey),
            words::EXPRESSION_PURE => MatchProperty::Fact(SyntaxProperty::ExpressionPure),
            words::NUMERIC_RADIX => MatchProperty::Fact(SyntaxProperty::NumericRadix),
            words::NUMERIC_VALUE => MatchProperty::Fact(SyntaxProperty::NumericValue),
            words::NUMERIC_DIGITS => MatchProperty::Fact(SyntaxProperty::NumericDigits),
            words::NUMERIC_SUFFIX => MatchProperty::Fact(SyntaxProperty::NumericSuffix),
            words::NUMERIC_FLOAT => MatchProperty::Fact(SyntaxProperty::NumericFloat),
            words::RANGE_END => MatchProperty::Fact(SyntaxProperty::RangeEnd),
            words::NUMERIC_ORDER => MatchProperty::Fact(SyntaxProperty::NumericOrder),
            words::RANGE_START => MatchProperty::Fact(SyntaxProperty::RangeStart),
            words::STATIC_NAME => MatchProperty::Fact(SyntaxProperty::StaticName),
            words::QUALIFIED_NAME => MatchProperty::Fact(SyntaxProperty::QualifiedName),
            words::NUMERIC_EXACT => MatchProperty::Fact(SyntaxProperty::NumericExact),
            words::STRING_DECODED => MatchProperty::Fact(SyntaxProperty::StringDecoded),
            words::STRING_RAW => MatchProperty::Fact(SyntaxProperty::StringRaw),
            words::STRING_ESCAPED => MatchProperty::Fact(SyntaxProperty::StringEscaped),
            words::FILE => MatchProperty::File,
            words::FILE_LINES => MatchProperty::FileLines,
            words::FILE_EXECUTABLE => MatchProperty::FileExecutable,
            words::FILE_MODULE => MatchProperty::FileModule,
            words::FILE_READABLE => MatchProperty::FileReadable,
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

/// Whether a syntax property produces bounded leaf strings eligible for regex predicates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum FactRegexEligibility {
    /// Bounded leaf string fact eligible for `matches` / `excludes`.
    Allowed,
    /// Non-string, closed-enum, or unbounded fact refused for regex predicates.
    Refused,
}

impl From<SyntaxProperty> for FactRegexEligibility {
    fn from(property: SyntaxProperty) -> Self {
        match property {
            SyntaxProperty::StringDecoded
            | SyntaxProperty::StaticName
            | SyntaxProperty::QualifiedName
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::PatternFlags
            | SyntaxProperty::PatternCharacter
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericSuffix => Self::Allowed,
            SyntaxProperty::ExpressionKey
            | SyntaxProperty::ExpressionPure
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericValue
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::RangeStart
            | SyntaxProperty::NumericOrder
            | SyntaxProperty::ConstantKey
            | SyntaxProperty::RangeEnd
            | SyntaxProperty::NumericExact
            | SyntaxProperty::StringRaw
            | SyntaxProperty::StringEscaped
            | SyntaxProperty::DecorationArguments
            | SyntaxProperty::BindingId
            | SyntaxProperty::BindingKind
            | SyntaxProperty::BindingState
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::BindingReads
            | SyntaxProperty::BindingWrites
            | SyntaxProperty::ScopeId
            | SyntaxProperty::FlowReachable
            | SyntaxProperty::FlowImplicitReturn
            | SyntaxProperty::PatternStatus
            | SyntaxProperty::PatternClass
            | SyntaxProperty::BindingDepth
            | SyntaxProperty::BindingValueReads
            | SyntaxProperty::BindingDeclaration
            | SyntaxProperty::FlowPath
            | SyntaxProperty::PatternSequence
            | SyntaxProperty::PatternIssue
            | SyntaxProperty::PatternReference => Self::Refused,
        }
    }
}

/// Proof that a regex comparison only targets lexical tokens or bounded string facts.
pub(super) struct CheckedRegexGuard;

impl TryFrom<(&StructuralMatch, &MatchCondition)> for CheckedRegexGuard {
    type Error = PatternFault;
    fn try_from((root, guard): (&StructuralMatch, &MatchCondition)) -> Result<Self, Self::Error> {
        guards::check_regex_guard(root, guard)?;
        Ok(Self)
    }
}

/// Proof that a `where (... or ...)` group contains only scalar predicates (no windows, flow paths, or multi-item collections).
pub(super) struct CheckedOrGroup;

impl TryFrom<&OrBranches> for CheckedOrGroup {
    type Error = PatternFault;
    fn try_from(group: &OrBranches) -> Result<Self, Self::Error> {
        guards::check_or_group(group)?;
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
                rules,
                directive,
                entry,
            } => EmissionPolicy::Comments {
                rules: rules.clone(),
                directive: directive.clone(),
                entry: entry.clone(),
            },
            WrittenSuppression::AuditComments {
                rules,
                directive,
                entry,
            } => EmissionPolicy::AuditComments {
                rules: rules.clone(),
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

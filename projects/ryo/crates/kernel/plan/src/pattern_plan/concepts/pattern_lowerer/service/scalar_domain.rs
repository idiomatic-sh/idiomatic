//! Compile-time value domains, property resolution, operator validation, and single-edge key inference.

use super::super::types::{FactRegexEligibility, KeyIndexability, TargetFieldIndexUse, WordKey};
use crate::pattern_lower::types::ScalarDomain;
use crate::pattern_plan::concepts::lowerer_keys::types::SlotPresence;
use crate::pattern_plan::constants as words;
use crate::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, MatchCondition, MatchElement,
    MatchProperty, MatchValue, Navigation, PatternFault, PolicyRequest, PolicyScope, Seal, Series,
    StructuralEdge, StructuralMatch,
};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_relations::description::types::{KindVocabulary, SyntaxProperty};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::WrittenSuppression;
use ryo_ryoql::query_tokens::types::WordText;

/// Collect capture slots bound inside a `StructuralMatch` or its non-`Absent` descendants.
fn collect_bound_shape_slots(shape: &StructuralMatch) -> FxHashSet<Count> {
    let mut bound = FxHashSet::with_hasher(FxBuildHasher);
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

/// Check whether a scalar expression reads `MatchProperty::FieldIndex` from a slot in `target_slots`.
fn reads_target_field_index(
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

/// Infer an equality key from `where` for existential `After`/`Before`, multi-valued `Field`/`Child`, and node-only `Descendant` edges.
pub(super) fn infer_edge_key(
    edge: &StructuralEdge,
    conditions: &[MatchCondition],
    available_owner_set: &FxHashSet<Count>,
) -> EdgeKey {
    if edge.seal != Seal::Exists {
        return EdgeKey::Unkeyed;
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
        return EdgeKey::Unkeyed;
    }
    let target_slot_set = collect_bound_shape_slots(&edge.target);
    if target_slot_set.is_empty() {
        return EdgeKey::Unkeyed;
    }
    if is_direct_child_or_field
        && conditions.iter().any(|cond| {
            reads_target_field_index(&target_slot_set, &cond.left) == TargetFieldIndexUse::Reads
                || reads_target_field_index(&target_slot_set, &cond.right)
                    == TargetFieldIndexUse::Reads
        })
    {
        return EdgeKey::Unkeyed;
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
            || key_indexability(*left_prop) != KeyIndexability::Indexable
            || (is_descendant && *left_prop == MatchProperty::FieldIndex)
        {
            continue;
        }
        let left_in = if matches!(target_slot_set.get(left_slot), Some(_)) {
            SlotPresence::Bound
        } else {
            SlotPresence::Absent
        };
        let right_in = if matches!(target_slot_set.get(right_slot), Some(_)) {
            SlotPresence::Bound
        } else {
            SlotPresence::Absent
        };
        if left_in != right_in {
            let (sibling, owner) = if left_in == SlotPresence::Bound {
                (*left_slot, *right_slot)
            } else {
                (*right_slot, *left_slot)
            };
            if matches!(available_owner_set.get(&owner), Some(_)) {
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
                    return candidate;
                }
                if fallback_nested == EdgeKey::Unkeyed {
                    fallback_nested = candidate;
                }
            }
        }
    }
    fallback_nested
}

/// Validate non-empty operator spellings against `vocabulary.fixed`.
pub(super) fn check_op_spellings(
    vocabulary: &KindVocabulary,
    names: &[WordText],
) -> Result<Vec<WordText>, PatternFault> {
    if names.is_empty() {
        return Err(PatternFault::Element);
    }
    let fixed_set: FxHashSet<WordKey<'_>> = vocabulary
        .fixed
        .iter()
        .map(|word| WordKey(word.as_ref()))
        .collect();
    for name in names {
        if matches!(fixed_set.get(&WordKey(name.as_ref())), None) {
            return Err(PatternFault::Element);
        }
    }
    Ok(names.to_vec())
}

/// Classify whether a scalar property can index a sibling equality key.
pub(super) fn key_indexability(property: MatchProperty) -> KeyIndexability {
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
        ) => KeyIndexability::Indexable,
        MatchProperty::File
        | MatchProperty::FileLines
        | MatchProperty::FileExecutable
        | MatchProperty::FileModule
        | MatchProperty::FileReadable
        | MatchProperty::Line
        | MatchProperty::EndLine
        | MatchProperty::Column
        | MatchProperty::Fact(_) => KeyIndexability::Unsupported,
    }
}

/// Classify the compile-time `ScalarDomain` of a lowered `MatchValue`.
pub(super) fn classify_domain(value: &MatchValue) -> ScalarDomain {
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

/// Resolve a surface property word into a closed `MatchProperty`.
pub(super) fn bind_property(word: &WordText) -> Result<MatchProperty, PatternFault> {
    Ok(match word.as_ref() {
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
    })
}

/// Classify whether a syntax property produces bounded leaf strings eligible for regex predicates.
pub(super) fn fact_regex_eligibility(property: SyntaxProperty) -> FactRegexEligibility {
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
        | SyntaxProperty::NumericSuffix => FactRegexEligibility::Allowed,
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
        | SyntaxProperty::PatternReference => FactRegexEligibility::Refused,
    }
}

/// Lower surface suppression syntax into a typed `EmissionPolicy`.
pub(super) fn bind_suppression(
    suppression: &WrittenSuppression,
    owner: PolicyScope,
) -> Result<EmissionPolicy, PatternFault> {
    Ok(match suppression {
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
        WrittenSuppression::Call(call) => {
            if call.name.as_ref() != words::ATTRIBUTES {
                return Err(PatternFault::Suppression(call.name.clone()));
            }
            EmissionPolicy::Suppress(PolicyRequest {
                argument: call.argument.clone(),
                owner,
            })
        }
    })
}

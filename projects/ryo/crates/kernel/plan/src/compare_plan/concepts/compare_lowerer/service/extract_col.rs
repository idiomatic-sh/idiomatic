//! Stage-1 `extract` column binding collection, lowering, and scalar regex/collection validation.

use super::super::super::super::errors::ComparePlanError;
use super::super::super::super::types::{CompareCellType, ExtractColumnPlan, ExtractExpr};
use super::super::constants::SPAN_NAME;
use super::super::schema::PlanTextSlice;
use super::super::types::{
    CollectionPropKind, ExtractRegexTarget, ExtractScalarFault, ExtractSlotProp, ScalarWalkStep,
};
use super::CompareLowererService;
use super::regex_glob;
use crate::pattern_lower::interface::PatternLowerServicePort;
use crate::pattern_lower::types::{ConditionEnv, LoweredScalar, ScalarDomain};
use crate::pattern_plan::types::{
    MatchClause, MatchElement, MatchProperty, MatchValue, PatternFault, Series,
};
use instrumentation::Instruments;
use ryo_relations::description::types::SyntaxProperty;
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{WrittenExtractColumn, WrittenValue};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;

/// Classify whether a syntax property is an eligible regex target in Stage-1 extraction.
fn extract_regex_target(property: SyntaxProperty) -> ExtractRegexTarget {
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
        | SyntaxProperty::NumericSuffix => ExtractRegexTarget::Allowed,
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
        | SyntaxProperty::PatternReference => ExtractRegexTarget::Refused,
    }
}

/// Classify whether a syntax property produces a multi-row collection.
fn collection_prop_kind(property: SyntaxProperty) -> CollectionPropKind {
    match property {
        SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::PatternReference
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::BindingDeclaration => CollectionPropKind::Collection,
        SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::RangeStart
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::ConstantKey
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::StaticName
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::NumericExact
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::DecorationTarget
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
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::FlowPath => CollectionPropKind::Scalar,
    }
}

/// Collect unique binding names referenced across `extract` columns after rejecting duplicate column names.
pub(super) fn collect_column_bindings(
    columns: &[WrittenExtractColumn],
) -> Result<Vec<WordText>, ComparePlanError> {
    let mut col_names = BTreeSet::new();
    let mut dup_col = ControlFlow::Continue(());
    for col in columns {
        if !col_names.insert(PlanTextSlice(col.name.as_ref())) {
            dup_col = ControlFlow::Break(&col.name);
            break;
        }
    }
    if let ControlFlow::Break(name) = dup_col {
        return Err(ComparePlanError::DuplicateColumn(name.clone()));
    }
    let mut seen_slots = BTreeSet::new();
    let mut extra_slot_refs: Vec<&WordText> = Vec::with_capacity(columns.len());
    let mut stack: Vec<&WrittenValue> = columns.iter().rev().map(|col| &col.value).collect();
    while let Some(cur) = stack.pop() {
        match cur {
            WrittenValue::Property(alias, _) => {
                if seen_slots.insert(PlanTextSlice(alias.as_ref())) {
                    extra_slot_refs.push(alias);
                }
            }
            WrittenValue::Tuple(items) | WrittenValue::Call(_, items) => {
                stack.extend(items.iter().rev());
            }
            WrittenValue::Add(lhs, rhs) | WrittenValue::Subtract(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            WrittenValue::Path(_)
            | WrittenValue::Bytes(_)
            | WrittenValue::ByteSet(_)
            | WrittenValue::NumberSet(_)
            | WrittenValue::TupleSet(_)
            | WrittenValue::Number(_)
            | WrittenValue::Param(_) => {}
        }
    }
    Ok(extra_slot_refs.into_iter().cloned().collect())
}

/// Collect all `(slot, property)` collection facts already expanded by `matcher`'s conditions.
pub(super) fn collect_expanded_collections(matcher: &MatchClause) -> BTreeSet<ExtractSlotProp> {
    let mut out = BTreeSet::new();
    let mut stack: Vec<&MatchValue> = Vec::with_capacity(
        matcher
            .conditions
            .len()
            .saturating_mul(2_usize)
            .max(4_usize),
    );
    for cond in &matcher.conditions {
        stack.push(&cond.left);
        stack.push(&cond.right);
    }
    while let Some(val) = stack.pop() {
        match val {
            MatchValue::Read(slot, MatchProperty::Fact(prop))
                if collection_prop_kind(*prop) == CollectionPropKind::Collection =>
            {
                out.extend([ExtractSlotProp {
                    slot: *slot,
                    property: *prop,
                }]);
            }
            MatchValue::Tuple(items) => stack.extend(items.iter()),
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
            MatchValue::Read(..)
            | MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_) => {}
        }
    }
    out
}

/// Check whether a peeled `target` expression is an eligible regex target for `pattern`.
fn check_regex_target_step(
    target: &MatchValue,
    pattern: PlanTextSlice<'_>,
    slot_elements: &BTreeMap<Count, MatchElement>,
) -> ExtractScalarFault {
    let allowed_fact = matches!(
        target,
        MatchValue::Between(_, _)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::Read(_, MatchProperty::File | MatchProperty::FileModule)
    ) || matches!(
        target,
        MatchValue::Read(_, MatchProperty::Fact(prop))
            if extract_regex_target(*prop) == ExtractRegexTarget::Allowed
    );
    let allowed_lexical = matches!(
        target,
        MatchValue::Read(slot, MatchProperty::Text)
            if matches!(
                slot_elements.get(slot),
                Some(MatchElement::Token | MatchElement::Line | MatchElement::File)
            )
    );
    if !allowed_fact && !allowed_lexical {
        return ExtractScalarFault::PatternElement;
    }
    match regex_glob::validate_byte_regex(pattern) {
        Ok(()) => ExtractScalarFault::Ok,
        Err(err) => ExtractScalarFault::InvalidRegex(err),
    }
}

/// Validate that one `ExtractExpr::Scalar` value satisfies regex-target and collection-expansion laws.
pub(super) fn validate_extract_scalar(
    val: &MatchValue,
    col_name: &WordText,
    slot_elements: &BTreeMap<Count, MatchElement>,
    expanded_collections: &BTreeSet<ExtractSlotProp>,
) -> Result<(), ComparePlanError> {
    let mut stack = vec![ScalarWalkStep::Value(val)];
    let mut fault = ExtractScalarFault::Ok;
    while let Some(step) = stack.pop() {
        match step {
            ScalarWalkStep::RegexTarget { target, pattern } => {
                if let MatchValue::Lower(inner)
                | MatchValue::NaturalKey(inner)
                | MatchValue::FirstInFile(inner)
                | MatchValue::PrevInFile(inner) = target
                {
                    stack.push(ScalarWalkStep::RegexTarget {
                        target: inner,
                        pattern,
                    });
                } else {
                    fault = check_regex_target_step(target, pattern, slot_elements);
                    if !matches!(fault, ExtractScalarFault::Ok) {
                        break;
                    }
                }
            }
            ScalarWalkStep::Value(cur) => match cur {
                MatchValue::CountMatches(inner, pattern)
                | MatchValue::DistinctMatches(inner, pattern) => {
                    stack.push(ScalarWalkStep::Value(inner));
                    stack.push(ScalarWalkStep::RegexTarget {
                        target: inner,
                        pattern: PlanTextSlice(pattern.as_ref()),
                    });
                }
                MatchValue::Maximum(_)
                | MatchValue::DistinctCount(_)
                | MatchValue::FirstInFile(_)
                | MatchValue::PrevInFile(_)
                | MatchValue::PriorCountInFile(_)
                | MatchValue::CountInFile(_)
                | MatchValue::Path(_)
                | MatchValue::Tuple(_)
                | MatchValue::ByteSet(_)
                | MatchValue::TupleSet(_) => {
                    fault = ExtractScalarFault::InvalidColumn;
                    break;
                }
                MatchValue::Read(slot, MatchProperty::Fact(prop))
                    if collection_prop_kind(*prop) == CollectionPropKind::Collection
                        && !expanded_collections.contains(&ExtractSlotProp {
                            slot: *slot,
                            property: *prop,
                        }) =>
                {
                    fault = ExtractScalarFault::InvalidColumn;
                    break;
                }
                MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs)
                | MatchValue::Concat(lhs, rhs) => {
                    stack.push(ScalarWalkStep::Value(lhs));
                    stack.push(ScalarWalkStep::Value(rhs));
                }
                MatchValue::StripPrefix(inner, _)
                | MatchValue::StripSuffix(inner, _)
                | MatchValue::Lower(inner)
                | MatchValue::NaturalKey(inner)
                | MatchValue::CharLen(inner) => {
                    stack.push(ScalarWalkStep::Value(inner));
                }
                MatchValue::Read(..)
                | MatchValue::Bytes(_)
                | MatchValue::Number(_)
                | MatchValue::Between(..)
                | MatchValue::LeadingGap(_)
                | MatchValue::TrailingGap(_)
                | MatchValue::AncestorCount(..)
                | MatchValue::ChildCount(..) => {}
            },
        }
    }
    match fault {
        ExtractScalarFault::Ok => Ok(()),
        ExtractScalarFault::PatternElement => Err(ComparePlanError::Pattern(PatternFault::Element)),
        ExtractScalarFault::InvalidColumn => {
            Err(ComparePlanError::InvalidExtractColumn(col_name.clone()))
        }
        ExtractScalarFault::InvalidRegex(err) => Err(err),
    }
}

impl<PL, I> CompareLowererService<PL, I>
where
    PL: PatternLowerServicePort,
    I: Instruments,
{
    /// Lower one `WrittenExtractColumn` into a typed `ExtractColumnPlan`.
    pub(super) fn lower_extract_column(
        &self,
        col: &WrittenExtractColumn,
        env: &mut ConditionEnv<'_>,
    ) -> Result<ExtractColumnPlan, ComparePlanError> {
        if let WrittenValue::Property(alias, prop) = &col.value
            && prop.as_ref() == SPAN_NAME
        {
            let slot = self.pattern_lowerer.resolve_slot(alias, env)?;
            return Ok(ExtractColumnPlan {
                name: col.name.clone(),
                cell_type: CompareCellType::Span,
                expr: ExtractExpr::SlotSpan(slot),
            });
        }
        if let WrittenValue::Call(func, args) = &col.value
            && func.as_ref() == SPAN_NAME
            && let [
                WrittenValue::Property(start_alias, first_prop),
                WrittenValue::Property(end_alias, second_prop),
            ] = args.as_slice()
            && first_prop.as_ref() == SPAN_NAME
            && second_prop.as_ref() == SPAN_NAME
        {
            let start_slot = self.pattern_lowerer.resolve_slot(start_alias, env)?;
            let end_slot = self.pattern_lowerer.resolve_slot(end_alias, env)?;
            return Ok(ExtractColumnPlan {
                name: col.name.clone(),
                cell_type: CompareCellType::Span,
                expr: ExtractExpr::HullSpan(start_slot, end_slot),
            });
        }
        let LoweredScalar { value: val, domain } =
            self.pattern_lowerer.lower_extract_scalar(&col.value, env)?;
        let cell_type = if matches!(val, MatchValue::Read(_, MatchProperty::File)) {
            CompareCellType::File
        } else {
            match domain {
                ScalarDomain::Text => CompareCellType::Text,
                ScalarDomain::Number => CompareCellType::Number,
                ScalarDomain::Expression | ScalarDomain::Tuple(_) => {
                    return Err(ComparePlanError::InvalidExtractColumn(col.name.clone()));
                }
            }
        };
        Ok(ExtractColumnPlan {
            name: col.name.clone(),
            cell_type,
            expr: ExtractExpr::Scalar(val),
        })
    }
}

//! Stage-1 `extract` column lowering, collection expansion checks, and regex target validation.

use super::super::errors::ComparePlanError;
use super::super::service::admit_check::{
    check_value_capabilities, validate_match_clause_admissibility,
};
use super::super::service::regex_check::clause::validate_match_clause_regexes;
use super::super::service::regex_check::validate_byte_regex;
use super::super::types::ExtractExpr;
use super::clause::lower_extract_column;
use super::{ExtractAccum, ExtractCtx};
use crate::pattern_plan::concepts::conditions::schema::ConditionEnv;
use crate::pattern_plan::schema::DescendantScans;
use crate::pattern_plan::types::{
    MatchClause, MatchElement, MatchProperty, MatchValue, PatternFault, Series,
};
use ryo_relations::description::types::SyntaxProperty;
use ryo_ryoql::pattern::types::{WrittenExtractClause, WrittenExtractColumn, WrittenValue};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;

/// Closed eligibility classification for regex-bearing extract expressions.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ExtractRegexTarget {
    /// Lexical token, line/file text, gap, or bounded leaf string fact.
    Allowed,
    /// Compound AST node text or ineligible property.
    Refused,
}

/// Closed classification for whether a syntax property produces a multi-row collection.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CollectionPropKind {
    /// Single-value property.
    Scalar,
    /// Multi-item collection property that requires condition expansion before scalar projection.
    Collection,
}

/// Closed validation outcome for one `ExtractExpr::Scalar` walk.
enum ExtractScalarFault {
    /// Expression is valid.
    Ok,
    /// Expression applies regex operations to an ineligible compound AST target.
    PatternElement,
    /// Expression projects an unsupported or unexpanded collection value.
    InvalidColumn,
    /// Regex failed byte-regex compilation or safety validation.
    InvalidRegex(ComparePlanError),
}

/// Classify whether `property` is a bounded leaf string fact eligible for regex operations.
const fn fact_regex_eligible(property: SyntaxProperty) -> ExtractRegexTarget {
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

/// Classify whether `property` expands candidate rows as a collection property.
const fn classify_collection_prop(property: SyntaxProperty) -> CollectionPropKind {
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

/// Collect unique binding variable names referenced across `columns`, rejecting duplicate column names.
pub(super) fn collect_column_bindings(
    columns: &[WrittenExtractColumn],
) -> Result<Vec<WordText>, ComparePlanError> {
    let mut col_names = BTreeSet::new();
    let mut dup_col = ControlFlow::Continue(());
    for col in columns {
        if !col_names.insert(col.name.as_ref()) {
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
                if seen_slots.insert(alias.as_ref()) {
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

/// Collect `(slot, property)` collection facts already expanded by `matcher` conditions.
fn collect_expanded_collection_reads(matcher: &MatchClause) -> BTreeSet<(Count, SyntaxProperty)> {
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
                if classify_collection_prop(*prop) == CollectionPropKind::Collection =>
            {
                out.extend([(*slot, *prop)]);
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

/// Worklist step for unified single-pass `ExtractExpr::Scalar` validation.
enum ScalarWalkStep<'a> {
    /// Validate general projection support on `MatchValue`.
    Value(&'a MatchValue),
    /// Peel wrapper functions and verify regex target eligibility before compiling `pattern`.
    RegexTarget(&'a MatchValue, &'a str),
}

/// Reusable iterative validator for post-expansion `ExtractExpr::Scalar` values.
struct ScalarValidator<'a> {
    /// Precomputed element kind per captured slot (O(1) lookup without re-walking `root`).
    slot_elements: &'a BTreeMap<usize, MatchElement>,
    /// Collection properties already expanded by the clause's `where` conditions.
    expanded_collections: &'a BTreeSet<(Count, SyntaxProperty)>,
    /// Reusable explicit traversal stack across columns.
    stack: Vec<ScalarWalkStep<'a>>,
}

impl<'a> ScalarValidator<'a> {
    /// Classify whether an unwrapped leaf `value` is eligible for regex operations.
    fn leaf_regex_allowed(&self, value: &MatchValue) -> ExtractRegexTarget {
        let allowed_fact = matches!(
            value,
            MatchValue::Between(_, _)
                | MatchValue::LeadingGap(_)
                | MatchValue::TrailingGap(_)
                | MatchValue::Read(_, MatchProperty::File | MatchProperty::FileModule)
        ) || matches!(
            value,
            MatchValue::Read(_, MatchProperty::Fact(prop))
                if fact_regex_eligible(*prop) == ExtractRegexTarget::Allowed
        );
        let allowed_lexical = matches!(
            value,
            MatchValue::Read(slot, MatchProperty::Text)
                if matches!(
                    self.slot_elements.get(&usize::from(*slot)),
                    Some(MatchElement::Token | MatchElement::Line | MatchElement::File)
                )
        );
        if allowed_fact || allowed_lexical {
            ExtractRegexTarget::Allowed
        } else {
            ExtractRegexTarget::Refused
        }
    }

    /// Validate regex targets and projection support on one `ExtractExpr::Scalar` value.
    fn validate(&mut self, val: &'a MatchValue) -> ExtractScalarFault {
        self.stack.clear();
        self.stack.shrink_to(64_usize);
        self.stack.push(ScalarWalkStep::Value(val));
        let mut fault = ExtractScalarFault::Ok;
        while let Some(step) = self.stack.pop() {
            match step {
                ScalarWalkStep::RegexTarget(target, pattern) => {
                    if let MatchValue::Lower(inner)
                    | MatchValue::NaturalKey(inner)
                    | MatchValue::FirstInFile(inner)
                    | MatchValue::PrevInFile(inner) = target
                    {
                        self.stack.push(ScalarWalkStep::RegexTarget(inner, pattern));
                    } else {
                        if self.leaf_regex_allowed(target) == ExtractRegexTarget::Refused {
                            fault = ExtractScalarFault::PatternElement;
                            break;
                        }
                        if let Err(err) = validate_byte_regex(pattern) {
                            fault = ExtractScalarFault::InvalidRegex(err);
                            break;
                        }
                    }
                }
                ScalarWalkStep::Value(cur) => match cur {
                    MatchValue::CountMatches(inner, pattern)
                    | MatchValue::DistinctMatches(inner, pattern) => {
                        self.stack.push(ScalarWalkStep::Value(inner));
                        self.stack
                            .push(ScalarWalkStep::RegexTarget(inner, pattern.as_ref()));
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
                        if classify_collection_prop(*prop) == CollectionPropKind::Collection
                            && !self.expanded_collections.contains(&(*slot, *prop)) =>
                    {
                        fault = ExtractScalarFault::InvalidColumn;
                        break;
                    }
                    MatchValue::Add(lhs, rhs)
                    | MatchValue::Subtract(lhs, rhs)
                    | MatchValue::Concat(lhs, rhs) => {
                        self.stack.push(ScalarWalkStep::Value(lhs));
                        self.stack.push(ScalarWalkStep::Value(rhs));
                    }
                    MatchValue::StripPrefix(inner, _)
                    | MatchValue::StripSuffix(inner, _)
                    | MatchValue::Lower(inner)
                    | MatchValue::NaturalKey(inner)
                    | MatchValue::CharLen(inner) => {
                        self.stack.push(ScalarWalkStep::Value(inner));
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
        fault
    }
}

/// Lower one expanded bound extraction matcher and validate all projected columns against `capabilities`.
pub(super) fn lower_bound_extract_clause(
    ctx: ExtractCtx<'_>,
    written: &WrittenExtractClause,
    matcher: MatchClause,
    mut names: Vec<WordText>,
    aliases: &BTreeMap<WordText, WordText>,
    acc: &mut ExtractAccum,
) -> Result<(), ComparePlanError> {
    let DescendantScans { .. } = DescendantScans::try_from((
        &matcher.root,
        ctx.vocabulary,
        ctx.capabilities.multi_valued_fields,
    ))?;
    validate_match_clause_regexes(&matcher)?;
    let slot_elements = validate_match_clause_admissibility(&matcher, ctx.capabilities)?;
    let expanded_collections = collect_expanded_collection_reads(&matcher);
    let slot_count_before = names.len();
    let mut cond_env = ConditionEnv {
        names: &mut names,
        aliases,
        consts: ctx.program.consts.as_slice(),
        vocabulary: ctx.vocabulary,
        node_count: ctx.node_count,
    };
    let mut cols = Vec::with_capacity(written.columns.len());
    for col in &written.columns {
        cols.push(lower_extract_column(col, &mut cond_env)?);
    }
    if names.len() != slot_count_before {
        let missing = match names.get(slot_count_before) {
            Some(found) => found.clone(),
            None => written.relation.clone(),
        };
        return Err(ComparePlanError::Pattern(PatternFault::Binding(missing)));
    }
    let mut validator = ScalarValidator {
        slot_elements: &slot_elements,
        expanded_collections: &expanded_collections,
        stack: Vec::with_capacity(8_usize),
    };
    let mut invalid_col = ControlFlow::Continue(());
    for col in &cols {
        if let ExtractExpr::Scalar(val) = &col.expr {
            match validator.validate(val) {
                ExtractScalarFault::Ok => {}
                ExtractScalarFault::PatternElement => {
                    return Err(ComparePlanError::Pattern(PatternFault::Element));
                }
                ExtractScalarFault::InvalidColumn => {
                    invalid_col = ControlFlow::Break(&col.name);
                    break;
                }
                ExtractScalarFault::InvalidRegex(err) => return Err(err),
            }
            check_value_capabilities(val, &slot_elements, ctx.capabilities)?;
        }
    }
    if let ControlFlow::Break(name) = invalid_col {
        return Err(ComparePlanError::InvalidExtractColumn(name.clone()));
    }
    acc.record_clause(matcher, &written.relation, cols)
}

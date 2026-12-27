//! Lower Stage-1 `match ...; extract <relation> (col = expr, ...);` clauses into `ExtractPlan`.

use super::errors::ComparePlanError;
use super::service::admit_check::{check_value_capabilities, validate_match_clause_admissibility};
use super::service::regex_check::{validate_byte_regex, validate_match_clause_regexes};
use super::types::{
    CompareCellType, ExtractClause, ExtractColumnPlan, ExtractExpr, ExtractPlan,
    RelationColumnSchema, RelationSchema,
};
use crate::pattern_plan::concepts::conditions::schema::{AssignedSlot, BoundScalar, ConditionEnv};
use crate::pattern_plan::schema::{DescendantScans, ScalarDomain};
use crate::pattern_plan::service::{RuleDefs, bind_clause_with_slots};
use crate::pattern_plan::types::{
    CaptureMode, MatchClause, MatchElement, MatchProperty, MatchValue, PatternFault, Series,
    StructuralMatch,
};
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities, SyntaxProperty};
use ryo_ryoql::pattern::types::{
    CaptureName, QueryProgram, WrittenClause, WrittenExtent, WrittenExtractClause,
    WrittenExtractColumn, WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;

/// Synthetic root binding name used when an `extract` clause's root is anonymous and no column binds a slot.
const SYNTHETIC_ROOT: &str = "__extract_root";

/// Built-in relation name reserved for file metadata and forbidden as an `extract` target.
const RESERVED_FILES_RELATION: &str = "files";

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

/// Find the `MatchElement` of a captured `slot` inside a lowered `StructuralMatch`.
fn slot_element(shape: &StructuralMatch, slot: Count) -> ControlFlow<MatchElement> {
    let mode = if slot == Count(0) {
        CaptureMode::Project
    } else {
        CaptureMode::Operand(slot)
    };
    let mut stack = vec![shape];
    while let Some(cur) = stack.pop() {
        if cur.capture == mode {
            return ControlFlow::Break(cur.element);
        }
        stack.extend(cur.edges.iter().rev().map(|edge| &edge.target));
    }
    ControlFlow::Continue(())
}

/// Classify whether `value` is a bounded lexical/fact target eligible for regex operations.
fn classify_extract_regex_target(
    root: &StructuralMatch,
    mut value: &MatchValue,
) -> ExtractRegexTarget {
    while let MatchValue::Lower(inner)
    | MatchValue::NaturalKey(inner)
    | MatchValue::FirstInFile(inner)
    | MatchValue::PrevInFile(inner) = value
    {
        value = inner;
    }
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
                slot_element(root, *slot),
                ControlFlow::Break(MatchElement::Token | MatchElement::Line | MatchElement::File)
            )
    );
    if allowed_fact || allowed_lexical {
        ExtractRegexTarget::Allowed
    } else {
        ExtractRegexTarget::Refused
    }
}

/// Collect `(slot, property)` collection facts already expanded by `matcher` conditions.
fn collect_expanded_collection_reads(
    matcher: &MatchClause,
    out: &mut BTreeSet<(Count, SyntaxProperty)>,
) {
    let mut stack: Vec<&MatchValue> = Vec::new();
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
}

/// Closed validation outcome for one `ExtractExpr::Scalar` walk.
enum ExtractScalarFault {
    /// Expression is valid.
    Ok,
    /// Expression applies regex operations to an ineligible compound AST target.
    PatternElement,
    /// Expression projects an unsupported or unexpanded collection value.
    InvalidColumn,
}

/// Validate post-expansion regex targets and projection support on one `ExtractExpr::Scalar`.
fn validate_extract_scalar(
    matcher: &MatchClause,
    col_name: &WordText,
    val: &MatchValue,
    expanded_collections: &BTreeSet<(Count, SyntaxProperty)>,
) -> Result<(), ComparePlanError> {
    let mut stack = vec![val];
    let mut fault = ExtractScalarFault::Ok;
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::CountMatches(inner, pattern)
            | MatchValue::DistinctMatches(inner, pattern) => {
                if classify_extract_regex_target(&matcher.root, inner)
                    == ExtractRegexTarget::Refused
                {
                    fault = ExtractScalarFault::PatternElement;
                    break;
                }
                validate_byte_regex(pattern.as_ref())?;
                stack.push(inner);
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
                    && !expanded_collections.contains(&(*slot, *prop)) =>
            {
                fault = ExtractScalarFault::InvalidColumn;
                break;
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
            | MatchValue::CharLen(inner) => stack.push(inner),
            MatchValue::Read(..)
            | MatchValue::Bytes(_)
            | MatchValue::Number(_)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..) => {}
        }
    }
    match fault {
        ExtractScalarFault::Ok => Ok(()),
        ExtractScalarFault::PatternElement => Err(ComparePlanError::Pattern(PatternFault::Element)),
        ExtractScalarFault::InvalidColumn => {
            Err(ComparePlanError::InvalidExtractColumn(col_name.clone()))
        }
    }
}

/// Collect all binding variable names referenced by a `WrittenValue`.
fn collect_value_bindings<'a>(
    value: &'a WrittenValue,
    seen: &mut BTreeSet<&'a str>,
    out: &mut Vec<&'a WordText>,
) {
    let mut stack = vec![value];
    while let Some(cur) = stack.pop() {
        match cur {
            WrittenValue::Property(alias, _) => {
                if seen.insert(alias.as_ref()) {
                    out.push(alias);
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
}

/// Lower one `WrittenExtractColumn` against the already-allocated capture slot table.
fn lower_extract_column(
    col: &WrittenExtractColumn,
    env: &mut ConditionEnv<'_>,
) -> Result<ExtractColumnPlan, ComparePlanError> {
    if let WrittenValue::Property(alias, prop) = &col.value
        && prop.as_ref() == "span"
    {
        let slot = AssignedSlot::from((&mut *env.names, env.aliases, alias)).0;
        return Ok(ExtractColumnPlan {
            name: col.name.clone(),
            cell_type: CompareCellType::Span,
            expr: ExtractExpr::SlotSpan(slot),
        });
    }
    if let WrittenValue::Call(func, args) = &col.value
        && func.as_ref() == "span"
        && let [
            WrittenValue::Property(start_alias, first_prop),
            WrittenValue::Property(end_alias, second_prop),
        ] = args.as_slice()
        && first_prop.as_ref() == "span"
        && second_prop.as_ref() == "span"
    {
        let start_slot = AssignedSlot::from((&mut *env.names, env.aliases, start_alias)).0;
        let end_slot = AssignedSlot::from((&mut *env.names, env.aliases, end_alias)).0;
        return Ok(ExtractColumnPlan {
            name: col.name.clone(),
            cell_type: CompareCellType::Span,
            expr: ExtractExpr::HullSpan(start_slot, end_slot),
        });
    }
    let BoundScalar(val) = BoundScalar::try_from((&col.value, env))?;
    let cell_type = if matches!(val, MatchValue::Read(_, MatchProperty::File)) {
        CompareCellType::File
    } else {
        match ScalarDomain::from(&val) {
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

/// Read-only lowering context threaded through Stage-1 extraction lowering helpers.
#[derive(Clone, Copy)]
struct ExtractCtx<'a> {
    /// Parsed and parameter-substituted query program.
    program: &'a QueryProgram,
    /// Target language grammar vocabulary.
    vocabulary: &'a KindVocabulary,
    /// Number of AST node kinds preceding token kinds in `vocabulary`.
    node_count: Count,
    /// Target provider's compile-time capability contract.
    capabilities: ProviderCapabilities,
}

/// Mutable accumulators threaded through `lower_one_extract`.
struct ExtractAccum {
    /// Lowered Stage-1 extraction clauses.
    clauses: Vec<ExtractClause>,
    /// Deduplicated relation schemas keyed by relation name.
    schema_by_rel: BTreeMap<WordText, RelationSchema>,
    /// Deterministic declaration order of extracted relations.
    extracted_order: Vec<WordText>,
}

/// Lower all Stage-1 `extract` clauses in `program` into an `ExtractPlan` validated against `capabilities`.
pub(super) fn lower_extract_plan_with_capabilities(
    program: &QueryProgram,
    vocabulary: &KindVocabulary,
    node_count: Count,
    hosted_schemas: &[RelationSchema],
    capabilities: ProviderCapabilities,
) -> Result<ExtractPlan, ComparePlanError> {
    let mut hosted_names = BTreeSet::new();
    let mut dup_hosted = ControlFlow::Continue(());
    for hosted in hosted_schemas {
        if !hosted_names.insert(hosted.name.as_ref()) {
            dup_hosted = ControlFlow::Break(&hosted.name);
            break;
        }
    }
    if let ControlFlow::Break(name) = dup_hosted {
        return Err(ComparePlanError::DuplicateRelation(name.clone()));
    }
    if program.extract_clauses.is_empty() {
        return Ok(ExtractPlan::empty());
    }
    let ctx = ExtractCtx {
        program,
        vocabulary,
        node_count,
        capabilities,
    };
    let mut acc = ExtractAccum {
        clauses: Vec::new(),
        schema_by_rel: BTreeMap::new(),
        extracted_order: Vec::new(),
    };

    for written in &program.extract_clauses {
        lower_one_extract(ctx, written, &hosted_names, &mut acc)?;
    }

    let schemas = acc
        .extracted_order
        .into_iter()
        .filter_map(|name| acc.schema_by_rel.get(&name).cloned())
        .collect();
    Ok(ExtractPlan {
        clauses: acc.clauses,
        schemas,
    })
}

/// Lower one `WrittenExtractClause` (potentially expanding disjunctive patterns into multiple `ExtractClause`s).
fn lower_one_extract(
    ctx: ExtractCtx<'_>,
    written: &WrittenExtractClause,
    hosted_names: &BTreeSet<&str>,
    acc: &mut ExtractAccum,
) -> Result<(), ComparePlanError> {
    if written.relation.as_ref() == RESERVED_FILES_RELATION {
        return Err(ComparePlanError::ReservedRelation(written.relation.clone()));
    }
    if hosted_names.contains(written.relation.as_ref()) {
        return Err(ComparePlanError::DuplicateRelation(
            written.relation.clone(),
        ));
    }
    if written.columns.is_empty() {
        return Err(ComparePlanError::InvalidExtractColumn(
            written.relation.clone(),
        ));
    }
    let mut col_names = BTreeSet::new();
    let mut seen_slots = BTreeSet::new();
    let mut extra_slot_refs = Vec::new();
    let mut dup_col = ControlFlow::Continue(());
    for col in &written.columns {
        if !col_names.insert(col.name.as_ref()) {
            dup_col = ControlFlow::Break(&col.name);
            break;
        }
        collect_value_bindings(&col.value, &mut seen_slots, &mut extra_slot_refs);
    }
    if let ControlFlow::Break(name) = dup_col {
        return Err(ComparePlanError::DuplicateColumn(name.clone()));
    }
    let extra_slots: Vec<WordText> = extra_slot_refs.into_iter().cloned().collect();

    let mut root = written.root.clone();
    let primary_emit = match &root.bind {
        CaptureName::Named(name) => name.clone(),
        CaptureName::Anonymous => {
            if let Some(first_slot) = extra_slots.first() {
                first_slot.clone()
            } else {
                let synth = WordText::from(SYNTHETIC_ROOT);
                root.bind = CaptureName::Named(synth.clone());
                synth
            }
        }
    };

    let synth_clause = WrittenClause {
        root,
        emit: primary_emit,
        extent: WrittenExtent::Single,
        conditions: written.conditions.clone(),
        or_groups: written.or_groups.clone(),
        suppression: written.suppression.clone(),
    };
    let defs = RuleDefs {
        patterns: ctx.program.patterns.as_slice(),
        steps: ctx.program.steps.as_slice(),
        consts: ctx.program.consts.as_slice(),
    };

    let bound_list = bind_clause_with_slots(
        defs,
        &synth_clause,
        &extra_slots,
        ctx.vocabulary,
        ctx.node_count,
        ctx.capabilities.multi_valued_fields,
    )?;
    for (matcher, names, aliases) in bound_list {
        lower_bound_extract_clause(ctx, written, matcher, names, &aliases, acc)?;
    }
    Ok(())
}

/// Lower one expanded bound extraction matcher and validate all projected columns against `capabilities`.
fn lower_bound_extract_clause(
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
    let mut expanded_collections = BTreeSet::new();
    collect_expanded_collection_reads(&matcher, &mut expanded_collections);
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
        let lowered_col = lower_extract_column(col, &mut cond_env)?;
        if let ExtractExpr::Scalar(val) = &lowered_col.expr {
            validate_extract_scalar(&matcher, &lowered_col.name, val, &expanded_collections)?;
            check_value_capabilities(val, &slot_elements, ctx.capabilities)?;
        }
        cols.push(lowered_col);
    }
    if names.len() != slot_count_before {
        let missing = names
            .get(slot_count_before)
            .cloned()
            .unwrap_or_else(|| written.relation.clone());
        return Err(ComparePlanError::Pattern(PatternFault::Binding(missing)));
    }
    let derived = RelationSchema {
        name: written.relation.clone(),
        columns: cols
            .iter()
            .map(|col| RelationColumnSchema {
                name: col.name.clone(),
                cell_type: col.cell_type,
            })
            .collect(),
    };
    if let Some(existing) = acc.schema_by_rel.get(&written.relation) {
        if existing.columns != derived.columns {
            return Err(ComparePlanError::SchemaMismatch(written.relation.clone()));
        }
    } else {
        drop(acc.schema_by_rel.insert(written.relation.clone(), derived));
    }
    if !acc.extracted_order.contains(&written.relation) {
        acc.extracted_order.push(written.relation.clone());
    }
    acc.clauses.push(ExtractClause {
        matcher,
        relation: written.relation.clone(),
        columns: cols,
    });
    Ok(())
}

/// Borrowed reader allowing `validate_query_with_capabilities` to accept `&impl PatternServicePort` directly.
pub(super) struct BorrowedParserReader<'a, P>(pub(super) &'a P);

impl<P: ryo_ryoql::pattern::interface::PatternServicePort>
    ryo_ryoql::pattern::interface::PatternServicePort for BorrowedParserReader<'_, P>
{
    fn parse(
        &self,
        source: ryo_ryoql::query_tokens::types::QueryView<'_>,
    ) -> Result<ryo_ryoql::pattern::types::MatchRule, ryo_ryoql::pattern::types::PatternError> {
        self.0.parse(source)
    }

    fn parse_program(
        &self,
        source: ryo_ryoql::query_tokens::types::QueryView<'_>,
    ) -> Result<QueryProgram, ryo_ryoql::pattern::types::PatternError> {
        self.0.parse_program(source)
    }
}

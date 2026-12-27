//! Stage-1 `ExtractPlan` compilation, demand propagation, and capability validation helpers.

use super::super::errors::CompareCompileError;
use super::super::schema::{
    CompiledExtractColumn, CompiledExtractSpec, ExtractProgram, ExtractRelationHeader,
};
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::vm_ir::schema::{CompiledRegex, FullRegexData};
use crate::direct_match::concepts::vm_ir::search::CompiledByteRegex;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::FactRead;
use instrumentation::{Instruments, PointName};
use ryo_language::walk::concepts::syntax_tree_provider::interface::ProviderCapabilities;
use ryo_language::{Flag, GrammarClosure, KindBits, SyntaxProperty};
use ryo_plan::compare_plan::types::{ExtractClause, ExtractColumnPlan, ExtractExpr, ExtractPlan};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, MatchClause, MatchCondition, MatchElement, MatchPlan, MatchProperty,
    MatchValue, Series, StructuralMatch,
};
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::PropertySupport;
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;

/// Reserved built-in relation name that cannot be produced by Stage-1 extraction.
const RESERVED_FILES_RELATION: &str = "files";

/// Closed eligibility classification for regex-bearing extract column expressions.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RegexTargetClass {
    /// Lexical token, line/file text, gap, or bounded leaf string fact.
    Allowed,
    /// Compound AST node text or ineligible fact property.
    Refused,
}

/// Classify whether `property` is a bounded leaf string fact eligible for regex predicates.
const fn fact_regex_eligible(property: SyntaxProperty) -> RegexTargetClass {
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
        | SyntaxProperty::NumericSuffix => RegexTargetClass::Allowed,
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
        | SyntaxProperty::PatternReference => RegexTargetClass::Refused,
    }
}

/// Return whether `property` is a multi-row collection property.
const fn is_collection_prop(property: SyntaxProperty) -> Flag {
    if matches!(
        property,
        SyntaxProperty::PatternCharacter
            | SyntaxProperty::PatternClass
            | SyntaxProperty::PatternReference
            | SyntaxProperty::PatternSequence
            | SyntaxProperty::PatternIssue
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::BindingDeclaration
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return whether `property` requires CFG analysis from the syntax provider.
const fn is_flow_prop(property: SyntaxProperty) -> Flag {
    if matches!(
        property,
        SyntaxProperty::FlowReachable
            | SyntaxProperty::FlowImplicitReturn
            | SyntaxProperty::FlowPath
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Locate the `MatchElement` of a bound capture `slot` inside `shape` (iterative worklist).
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
fn classify_regex_target(root: &StructuralMatch, mut value: &MatchValue) -> RegexTargetClass {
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
            if fact_regex_eligible(*prop) == RegexTargetClass::Allowed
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
        RegexTargetClass::Allowed
    } else {
        RegexTargetClass::Refused
    }
}

/// Collect `(slot, property)` collection reads already expanded by `matcher.conditions`.
fn collect_expanded_collections(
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
                if is_collection_prop(*prop) == Flag::Raised =>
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

/// Demands discovered inside an extraction column expression that must propagate to Stage-1 compilation.
struct ExtractColumnDemands {
    /// `(slot, kinds)` pairs required by `AncestorCount` in extraction columns.
    anc_counts: Vec<(Count, Vec<KindBits>)>,
    /// Slots reading `MatchProperty::FieldIndex`.
    field_index_slots: BTreeSet<Count>,
    /// `(slot, prop)` flow-fact reads requiring control-flow evaluation.
    flow_reads: BTreeSet<(Count, SyntaxProperty)>,
}

/// Record one `AncestorCount` demand into `demands`.
fn record_anc_count_demand(demands: &mut ExtractColumnDemands, slot: Count, kinds: &[KindBits]) {
    demands.anc_counts.push((slot, kinds.to_vec()));
}

/// Compile one Stage-1 inline extract regex pattern at pack compile time.
fn compile_extract_byte_regex(pattern: &str) -> Result<CompiledRegex, CompareCompileError> {
    let compiled = CompiledByteRegex::new(pattern)
        .ok()
        .ok_or(CompareCompileError::InvalidRegex)?;
    Ok(CompiledRegex::Full(Box::new(FullRegexData {
        regex: compiled,
        min_len: 0_usize,
        has_first_byte: Flag::Lowered,
        first_byte: [0_u64; 2],
    })))
}

/// Validate and compile metadata for one Stage-1 `ExtractExpr::Scalar`, collecting Stage-1 demands.
fn collect_extract_value_meta(
    root: &StructuralMatch,
    val: &MatchValue,
    expanded_collections: &BTreeSet<(Count, SyntaxProperty)>,
    regexes: &mut Vec<CompiledRegex>,
    reads: &mut BTreeSet<FactRead>,
    demands: &mut ExtractColumnDemands,
) -> Result<(), CompareCompileError> {
    let mut stack = vec![val];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::Read(slot, MatchProperty::Fact(property)) => {
                if is_collection_prop(*property) == Flag::Raised
                    && !expanded_collections.contains(&(*slot, *property))
                {
                    return Err(CompareCompileError::UnsupportedExtractExpr);
                }
                if is_flow_prop(*property) == Flag::Raised {
                    demands.flow_reads.extend([(*slot, *property)]);
                }
                reads.extend([FactRead {
                    slot: *slot,
                    property: *property,
                }]);
            }
            MatchValue::Read(slot, MatchProperty::FieldIndex) => {
                demands.field_index_slots.extend([*slot]);
            }
            MatchValue::AncestorCount(slot, kinds) => {
                record_anc_count_demand(demands, *slot, kinds);
            }
            MatchValue::CountMatches(inner, pattern)
            | MatchValue::DistinctMatches(inner, pattern) => {
                if classify_regex_target(root, inner) == RegexTargetClass::Refused {
                    return Err(CompareCompileError::InvalidRegex);
                }
                regexes.push(compile_extract_byte_regex(pattern.as_ref())?);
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
                return Err(CompareCompileError::UnsupportedExtractExpr);
            }
            MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner) => stack.push(inner),
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            MatchValue::Bytes(_)
            | MatchValue::Number(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::ChildCount(..) => {}
        }
    }
    Ok(())
}

/// Push one `AncestorCount` demand condition into `matcher.conditions`.
fn push_anc_count_demand(matcher: &mut MatchClause, slot: Count, kinds: &[KindBits]) {
    matcher.conditions.push(MatchCondition {
        left: MatchValue::AncestorCount(slot, kinds.to_vec()),
        comparison: Comparison::AtLeast,
        right: MatchValue::Number(Integer::from(0_i64)),
    });
}

/// Propagate extraction column demands into `matcher.conditions` so Stage-1 compilation activates them.
fn apply_column_demands(matcher: &mut MatchClause, demands: &ExtractColumnDemands) {
    let mut seen_anc_queries: BTreeSet<(Count, &[KindBits])> = BTreeSet::new();
    for (slot, kinds) in &demands.anc_counts {
        if seen_anc_queries.insert((*slot, kinds.as_slice())) {
            push_anc_count_demand(matcher, *slot, kinds);
        }
    }
    for &slot in &demands.field_index_slots {
        matcher.conditions.push(MatchCondition {
            left: MatchValue::Read(slot, MatchProperty::FieldIndex),
            comparison: Comparison::AtLeast,
            right: MatchValue::Number(Integer::from(0_i64)),
        });
    }
    for &(slot, prop) in &demands.flow_reads {
        matcher.conditions.push(MatchCondition {
            left: MatchValue::Read(slot, MatchProperty::Fact(prop)),
            comparison: Comparison::AtLeast,
            right: MatchValue::Number(Integer::from(i64::MIN)),
        });
    }
}

/// Collect the element category (`Node`, `Token`, etc.) bound to each capture slot in `shape` (iterative).
fn collect_slot_elements(shape: &StructuralMatch, out: &mut BTreeMap<usize, MatchElement>) {
    let mut stack = vec![shape];
    while let Some(cur) = stack.pop() {
        match cur.capture {
            CaptureMode::Project => {
                out.extend([(0_usize, cur.element)]);
            }
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => {
                out.extend([(usize::from(slot), cur.element)]);
            }
            CaptureMode::Local => {}
        }
        stack.extend(cur.edges.iter().rev().map(|edge| &edge.target));
    }
}

/// Verify that every fact read required by an extract column is supported by `capabilities`.
fn validate_extract_reads_capabilities(
    reads: &BTreeSet<FactRead>,
    slot_elements: &BTreeMap<usize, MatchElement>,
    capabilities: ProviderCapabilities,
) -> Result<(), CompareCompileError> {
    for read in reads {
        if capabilities.supported_properties.support(read.property) == PropertySupport::Unsupported
        {
            return Err(CompareCompileError::DirectCompile(
                DirectCompileError::UnsupportedProperty(read.property),
            ));
        }
        if slot_elements.get(&usize::from(read.slot)) == Some(&MatchElement::Token)
            && capabilities.token_properties.support(read.property) == PropertySupport::Unsupported
        {
            return Err(CompareCompileError::DirectCompile(
                DirectCompileError::UnsupportedProperty(read.property),
            ));
        }
    }
    Ok(())
}

/// Collect all capture slots referenced by an `ExtractExpr::Scalar` value (iterative).
fn collect_extract_val_slots(val: &MatchValue, out: &mut BTreeSet<Count>) {
    let mut stack = vec![val];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::Read(slot, _)
            | MatchValue::LeadingGap(slot)
            | MatchValue::TrailingGap(slot)
            | MatchValue::AncestorCount(slot, _)
            | MatchValue::ChildCount(slot, _) => out.extend([*slot]),
            MatchValue::Between(lhs, rhs) => out.extend([*lhs, *rhs]),
            MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::CountMatches(inner, _)
            | MatchValue::DistinctMatches(inner, _) => stack.push(inner),
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            MatchValue::Bytes(_)
            | MatchValue::Number(_)
            | MatchValue::Path(_)
            | MatchValue::Tuple(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_)
            | MatchValue::FirstInFile(_)
            | MatchValue::PrevInFile(_)
            | MatchValue::PriorCountInFile(_)
            | MatchValue::CountInFile(_) => {}
        }
    }
}

/// Compiled column metadata, Stage-1 demands, and exported slot list for one `ExtractClause`.
struct CompiledClauseColumns {
    /// Compiled column evaluators aligned with the target relation schema.
    columns: Box<[CompiledExtractColumn]>,
    /// Stage-1 ancestor, field-index, and flow demands required by `columns`.
    demands: ExtractColumnDemands,
    /// Capture slots read by `columns` that must remain exported by the VM.
    exported: Box<[Count]>,
}

/// Compile one column projection for an `ExtractClause` with auto-deduped fact reads.
fn compile_one_extract_column(
    root: &StructuralMatch,
    col: &ExtractColumnPlan,
    expanded_collections: &BTreeSet<(Count, SyntaxProperty)>,
    slot_elements: &BTreeMap<usize, MatchElement>,
    capabilities: ProviderCapabilities,
    demands: &mut ExtractColumnDemands,
    exported_slots: &mut BTreeSet<Count>,
) -> Result<CompiledExtractColumn, CompareCompileError> {
    let mut regexes = Vec::new();
    let mut reads = BTreeSet::new();
    match &col.expr {
        ExtractExpr::SlotSpan(slot) => exported_slots.extend([*slot]),
        ExtractExpr::HullSpan(start_slot, end_slot) => {
            exported_slots.extend([*start_slot, *end_slot]);
        }
        ExtractExpr::Scalar(val) => {
            collect_extract_val_slots(val, exported_slots);
            collect_extract_value_meta(
                root,
                val,
                expanded_collections,
                &mut regexes,
                &mut reads,
                demands,
            )?;
        }
    }
    validate_extract_reads_capabilities(&reads, slot_elements, capabilities)?;
    Ok(CompiledExtractColumn {
        cell_type: col.cell_type,
        expr: col.expr.clone(),
        regexes: regexes.into_boxed_slice(),
        reads: reads.into_iter().collect(),
    })
}

/// Compile all columns for one `ExtractClause`, returning compiled columns, demands, and exported slots.
fn compile_extract_clause_columns(
    clause: &ExtractClause,
    capabilities: ProviderCapabilities,
) -> Result<CompiledClauseColumns, CompareCompileError> {
    let mut slot_elements = BTreeMap::new();
    collect_slot_elements(&clause.matcher.root, &mut slot_elements);
    let mut expanded_collections = BTreeSet::new();
    collect_expanded_collections(&clause.matcher, &mut expanded_collections);
    let mut demands = ExtractColumnDemands {
        anc_counts: Vec::new(),
        field_index_slots: BTreeSet::new(),
        flow_reads: BTreeSet::new(),
    };
    let mut exported_slots = BTreeSet::new();
    let mut cols = Vec::with_capacity(clause.columns.len());
    for col in &clause.columns {
        cols.push(compile_one_extract_column(
            &clause.matcher.root,
            col,
            &expanded_collections,
            &slot_elements,
            capabilities,
            &mut demands,
            &mut exported_slots,
        )?);
    }
    Ok(CompiledClauseColumns {
        columns: cols.into_boxed_slice(),
        demands,
        exported: exported_slots.into_iter().collect(),
    })
}

/// Build one Stage-1 `MatchPlan` from `matcher` augmented with extraction column demands.
fn build_extract_match_plan(matcher: &MatchClause, demands: &ExtractColumnDemands) -> MatchPlan {
    let mut augmented = matcher.clone();
    apply_column_demands(&mut augmented, demands);
    MatchPlan {
        first: augmented,
        alternatives: Vec::new(),
    }
}

/// Compile a Stage-1 `ExtractPlan` against `grammar` and `capabilities` into a screened `ExtractProgram`.
pub(super) fn compile_extract_plan_with_capabilities(
    grammar: &[GrammarClosure],
    capabilities: ProviderCapabilities,
    plan: &ExtractPlan,
    instruments: &impl Instruments,
) -> Result<ExtractProgram, CompareCompileError> {
    let mut relation_by_name: BTreeMap<&str, usize> = BTreeMap::new();
    let mut relations_vec = Vec::with_capacity(plan.schemas.len());
    for schema in &plan.schemas {
        if schema.name.as_ref() == RESERVED_FILES_RELATION {
            return Err(CompareCompileError::ReservedRelation);
        }
        let rel_idx = relations_vec.len();
        if relation_by_name
            .insert(schema.name.as_ref(), rel_idx)
            .is_some()
        {
            return Err(CompareCompileError::DuplicateRelation);
        }
        relations_vec.push(ExtractRelationHeader {
            name: Box::from(schema.name.as_ref()),
            columns: schema
                .columns
                .iter()
                .map(|col| Box::from(col.name.as_ref()))
                .collect(),
        });
    }
    let relations: Box<[ExtractRelationHeader]> = relations_vec.into_boxed_slice();

    let mut match_plans = Vec::with_capacity(plan.clauses.len());
    let mut specs = Vec::with_capacity(plan.clauses.len());
    let mut extra_exported: Vec<Box<[Count]>> = Vec::with_capacity(plan.clauses.len());
    for clause in &plan.clauses {
        if clause.relation.as_ref() == RESERVED_FILES_RELATION {
            return Err(CompareCompileError::ReservedRelation);
        }
        let Some(&relation_index) = relation_by_name.get(clause.relation.as_ref()) else {
            return Err(CompareCompileError::UnknownRelation);
        };
        let Some(header) = relations.get(relation_index) else {
            return Err(CompareCompileError::UnknownRelation);
        };
        if clause.columns.len() != header.columns.len() {
            return Err(CompareCompileError::UnknownRelation);
        }
        let compiled = compile_extract_clause_columns(clause, capabilities)?;
        match_plans.push(build_extract_match_plan(&clause.matcher, &compiled.demands));
        extra_exported.push(compiled.exported);
        specs.push(CompiledExtractSpec {
            relation_index,
            columns: compiled.columns,
        });
    }

    let direct = instruments.measure(PointName::from(module_path!()), || {
        compiler::service::pack::compile_pack_with_exports(
            grammar,
            capabilities,
            &match_plans,
            &extra_exported,
        )
    })?;
    Ok(ExtractProgram {
        direct,
        relations,
        specs: specs.into_boxed_slice(),
    })
}

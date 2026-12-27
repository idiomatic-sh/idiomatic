//! Profiled multi-stage query planner implementing `ComparePlanServicePort` and `validate_query`.

pub(in crate::compare_plan) mod admit_check;
pub mod join_check;
pub mod regex_check;

use self::admit_check::validate_match_clause_admissibility;
use self::regex_check::validate_match_clause_regexes;
use super::errors::ComparePlanError;
use super::extract::lower_extract_plan_with_capabilities;
use super::interface::ComparePlanServicePort;
use super::lower::lower_compare_plan;
use super::substitute::substitute_program;
use super::types::{
    CompareClause, ComparePredicate, ParamValue, ParameterBindings, QueryPlan, RelationSchema,
    StageOneMatch, ValidatedQuery,
};
use crate::pattern_plan::service::{RuleDefs, lower_clauses_with_capabilities};
use crate::pattern_plan::types::{MatchPlan, PatternFault};
use instrumentation::Instruments;
use rustc_hash::FxHashSet;
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::{
    KindVocabulary, MultiValuedFields, ProviderCapabilities, RawNameNormalization,
    SyntaxPropertyMask,
};
use ryo_ryoql::pattern::interface::PatternServicePort;
use ryo_ryoql::pattern::types::{
    ConstDefinition, ConstValue, MatchRule, ParamDefinition, ParamType, QueryProgram, WrittenClause,
};
use ryo_ryoql::query_tokens::types::{QueryView, WordText};
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;

/// Profiled planner lowering parameterized Stage-1 and Stage-2 RyoQL queries.
pub(super) struct ComparePlanService<P, I> {
    /// Front-end RyoQL parser.
    parser: P,
    /// Measurement kit recording planning phases.
    instruments: I,
}

impl<P, I> ComparePlanService<P, I>
where
    I: Instruments,
{
    /// Bind the selected parser and instrumentation recorder.
    pub(super) const fn new(parser: P, instruments: I) -> Self {
        Self {
            parser,
            instruments,
        }
    }
}

/// Collect all relation names referenced anywhere inside a lowered `ComparePredicate`.
fn collect_predicate_relations<'a>(
    pred: &'a ComparePredicate,
    seen: &mut BTreeSet<&'a str>,
    out: &mut Vec<&'a WordText>,
) {
    let mut stack = vec![pred];
    while let Some(cur) = stack.pop() {
        match cur {
            ComparePredicate::True | ComparePredicate::Compare(_) => {}
            ComparePredicate::And(lhs, rhs) | ComparePredicate::Or(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            ComparePredicate::NotExists {
                relation,
                predicate,
            }
            | ComparePredicate::Exists {
                relation,
                predicate,
            }
            | ComparePredicate::Count {
                relation,
                predicate,
                ..
            } => {
                if seen.insert(relation.as_ref()) {
                    out.push(relation);
                }
                stack.push(predicate);
            }
            ComparePredicate::Cyclic { edge_relation, .. } => {
                if seen.insert(edge_relation.as_ref()) {
                    out.push(edge_relation);
                }
            }
        }
    }
}

/// Collect all distinct relation names referenced by one lowered `CompareClause`.
fn collect_clause_relations<'a>(
    clause: &'a CompareClause,
    seen: &mut BTreeSet<&'a str>,
    out: &mut Vec<&'a WordText>,
) {
    for binding in &clause.bindings {
        if seen.insert(binding.relation.as_ref()) {
            out.push(&binding.relation);
        }
    }
    collect_predicate_relations(&clause.predicate, seen, out);
}

/// Collect all distinct relation names referenced across all Stage-2 `CompareClause`s.
fn collect_referenced_relations(clauses: &[CompareClause]) -> Vec<WordText> {
    let mut seen = BTreeSet::new();
    let mut refs = Vec::new();
    for clause in clauses {
        collect_clause_relations(clause, &mut seen, &mut refs);
    }
    refs.into_iter().cloned().collect()
}

/// Build one synthetic `(name, dummy_value)` parameter binding validated against `allowed`.
fn synthetic_param_entry(
    param: &ParamDefinition,
    allowed: &BTreeMap<&str, ParamType>,
) -> Result<(WordText, ParamValue), ComparePlanError> {
    if !allowed.is_empty() {
        let Some(&expected_type) = allowed.get(param.name.as_ref()) else {
            return Err(ComparePlanError::UndeclaredParam(param.name.clone()));
        };
        if expected_type != param.param_type {
            return Err(ComparePlanError::ParamTypeMismatch(param.name.clone()));
        }
    }
    let dummy = match param.param_type {
        ParamType::Text => ParamValue::Text(WordText::from("__param")),
        ParamType::Number => ParamValue::Number(Integer::from(1_i64)),
        ParamType::TextList => ParamValue::TextList(vec![WordText::from("__param")]),
        ParamType::NumberList => ParamValue::NumberList(vec![Integer::from(1_i64)]),
    };
    Ok((param.name.clone(), dummy))
}

/// Build dummy typed `ParameterBindings` for static `validate_query` checks without runtime values.
fn synthetic_validation_bindings(
    program_params: &[ParamDefinition],
    declared_params: &[ParamDefinition],
) -> Result<ParameterBindings, ComparePlanError> {
    let mut allowed: BTreeMap<&str, ParamType> = BTreeMap::new();
    let mut dup_decl = ControlFlow::Continue(());
    for decl in declared_params {
        if allowed
            .insert(decl.name.as_ref(), decl.param_type)
            .is_some()
        {
            dup_decl = ControlFlow::Break(&decl.name);
            break;
        }
    }
    if let ControlFlow::Break(name) = dup_decl {
        return Err(ComparePlanError::DuplicateParam(name.clone()));
    }
    let entries = program_params
        .iter()
        .map(|param| synthetic_param_entry(param, &allowed))
        .collect::<Result<BTreeMap<_, _>, _>>()?;
    Ok(ParameterBindings(entries))
}

/// Validate one `const` declaration after parameter substitution.
fn validate_const_definition(constant: &ConstDefinition) -> Result<(), ComparePlanError> {
    let valid = match &constant.value {
        ConstValue::Words(words) => !words.is_empty(),
        ConstValue::Tuples(rows) => rows.first().is_some_and(|first| {
            first.len() >= 2 && rows.iter().all(|row| row.len() == first.len())
        }),
        ConstValue::Param(name) => {
            return Err(ComparePlanError::Pattern(PatternFault::Definition(
                name.clone(),
            )));
        }
    };
    if !valid {
        return Err(ComparePlanError::Pattern(PatternFault::Element));
    }
    Ok(())
}

/// Validate shared `pattern`, `step`, and `const` declarations uniformly for every query stage.
fn validate_program_declarations(program: &QueryProgram) -> Result<(), ComparePlanError> {
    let mut declarations = FxHashSet::default();
    let mut dup_name = ControlFlow::Continue(());
    for name in program
        .patterns
        .iter()
        .map(|def| &def.name)
        .chain(program.steps.iter().map(|def| &def.name))
        .chain(program.consts.iter().map(|def| &def.name))
    {
        if !declarations.insert(name) {
            dup_name = ControlFlow::Break(name);
            break;
        }
    }
    if let ControlFlow::Break(name) = dup_name {
        return Err(ComparePlanError::Pattern(PatternFault::Duplicate(
            name.clone(),
        )));
    }
    for constant in &program.consts {
        validate_const_definition(constant)?;
    }
    Ok(())
}

/// Lower borrowed rule declarations and match clauses against `vocabulary` and `capabilities`.
fn lower_clauses_with_caps(
    defs: RuleDefs<'_>,
    first: &WrittenClause,
    alternatives: &[WrittenClause],
    vocabulary: &KindVocabulary,
    node_count: Count,
    capabilities: ProviderCapabilities,
) -> Result<MatchPlan, ComparePlanError> {
    Ok(lower_clauses_with_capabilities(
        defs,
        first,
        alternatives,
        vocabulary,
        node_count,
        capabilities,
    )?)
}

/// Lower a parsed and parameter-substituted `QueryProgram` into a full `QueryPlan` validated against `capabilities`.
fn lower_program(
    substituted: &QueryProgram,
    vocabulary: &KindVocabulary,
    node_count: Count,
    hosted_schemas: &[RelationSchema],
    capabilities: ProviderCapabilities,
) -> Result<QueryPlan, ComparePlanError> {
    validate_program_declarations(substituted)?;
    let match_plan = if let Some((first, rest)) = substituted.match_clauses.split_first() {
        let defs = RuleDefs {
            patterns: substituted.patterns.as_slice(),
            steps: substituted.steps.as_slice(),
            consts: substituted.consts.as_slice(),
        };
        let lowered_match =
            lower_clauses_with_caps(defs, first, rest, vocabulary, node_count, capabilities)?;
        validate_match_clause_regexes(&lowered_match.first)?;
        drop(validate_match_clause_admissibility(
            &lowered_match.first,
            capabilities,
        )?);
        for alt in &lowered_match.alternatives {
            validate_match_clause_regexes(alt)?;
            drop(validate_match_clause_admissibility(alt, capabilities)?);
        }
        StageOneMatch::Present(Box::new(lowered_match))
    } else {
        StageOneMatch::Absent
    };
    let extract_plan = lower_extract_plan_with_capabilities(
        substituted,
        vocabulary,
        node_count,
        hosted_schemas,
        capabilities,
    )?;
    let compare_plan = lower_compare_plan(
        &substituted.compare_clauses,
        &substituted.consts,
        hosted_schemas,
        &extract_plan.schemas,
    )?;
    Ok(QueryPlan {
        match_plan,
        extract_plan,
        compare_plan,
    })
}

impl<P, I> ComparePlanServicePort for ComparePlanService<P, I>
where
    P: PatternServicePort,
    I: Instruments,
{
    fn plan_query_with_capabilities(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        bindings: &ParameterBindings,
        capabilities: ProviderCapabilities,
    ) -> Result<QueryPlan, ComparePlanError> {
        self.instruments.measure(module_path!().into(), || {
            let parsed = self.parser.parse_program(source)?;
            let substituted = substitute_program(parsed, bindings)?;
            lower_program(
                &substituted,
                vocabulary,
                node_count,
                hosted_schemas,
                capabilities,
            )
        })
    }

    fn plan_query(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        bindings: &ParameterBindings,
    ) -> Result<QueryPlan, ComparePlanError> {
        self.plan_query_with_capabilities(
            source,
            vocabulary,
            node_count,
            hosted_schemas,
            bindings,
            ProviderCapabilities {
                supported_properties: SyntaxPropertyMask::ALL,
                token_properties: SyntaxPropertyMask::ALL,
                static_name_raw_bytes: RawNameNormalization::Normalized,
                multi_valued_fields: MultiValuedFields::EMPTY,
            },
        )
    }

    fn lower_with_params_and_capabilities(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
        bindings: &ParameterBindings,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, ComparePlanError> {
        self.instruments.measure(module_path!().into(), || {
            let parsed = self.parser.parse_program(source)?;
            let substituted = substitute_program(parsed, bindings)?;
            let Some((first, rest)) = substituted.match_clauses.split_first() else {
                return Err(ComparePlanError::MissingMatchClause);
            };
            let defs = RuleDefs {
                patterns: substituted.patterns.as_slice(),
                steps: substituted.steps.as_slice(),
                consts: substituted.consts.as_slice(),
            };
            let lowered_match =
                lower_clauses_with_caps(defs, first, rest, vocabulary, node_count, capabilities)?;
            validate_match_clause_regexes(&lowered_match.first)?;
            drop(validate_match_clause_admissibility(
                &lowered_match.first,
                capabilities,
            )?);
            for alt in &lowered_match.alternatives {
                validate_match_clause_regexes(alt)?;
                drop(validate_match_clause_admissibility(alt, capabilities)?);
            }
            Ok(lowered_match)
        })
    }

    fn lower_with_params(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
        bindings: &ParameterBindings,
    ) -> Result<MatchPlan, ComparePlanError> {
        self.lower_with_params_and_capabilities(
            source,
            vocabulary,
            node_count,
            bindings,
            ProviderCapabilities {
                supported_properties: SyntaxPropertyMask::ALL,
                token_properties: SyntaxPropertyMask::ALL,
                static_name_raw_bytes: RawNameNormalization::Normalized,
                multi_valued_fields: MultiValuedFields::EMPTY,
            },
        )
    }

    fn validate_query_with_capabilities(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        declared_params: &[ParamDefinition],
        capabilities: ProviderCapabilities,
    ) -> Result<ValidatedQuery, ComparePlanError> {
        self.instruments.measure(module_path!().into(), || {
            let parsed = self.parser.parse_program(source)?;
            let bindings = synthetic_validation_bindings(&parsed.params, declared_params)?;
            let substituted = substitute_program(parsed, &bindings)?;
            let plan = lower_program(
                &substituted,
                vocabulary,
                node_count,
                hosted_schemas,
                capabilities,
            )?;
            let match_clauses = match &plan.match_plan {
                StageOneMatch::Absent => Count(0_usize),
                StageOneMatch::Present(mp) => Count(1_usize + mp.alternatives.len()),
            };
            let extracted_relations = plan
                .extract_plan
                .schemas
                .iter()
                .map(|schema| schema.name.clone())
                .collect();
            let referenced_relations = collect_referenced_relations(&plan.compare_plan.clauses);
            Ok(ValidatedQuery {
                params: substituted.params,
                match_clauses,
                extract_clauses: Count(plan.extract_plan.clauses.len()),
                compare_clauses: Count(plan.compare_plan.clauses.len()),
                extracted_relations,
                referenced_relations,
            })
        })
    }

    fn validate_query(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        declared_params: &[ParamDefinition],
    ) -> Result<ValidatedQuery, ComparePlanError> {
        self.validate_query_with_capabilities(
            source,
            vocabulary,
            node_count,
            hosted_schemas,
            declared_params,
            ProviderCapabilities {
                supported_properties: SyntaxPropertyMask::ALL,
                token_properties: SyntaxPropertyMask::ALL,
                static_name_raw_bytes: RawNameNormalization::Normalized,
                multi_valued_fields: MultiValuedFields::EMPTY,
            },
        )
    }
}

/// Bundled vocabulary, schema, parameter, and capability contract for `validate_query_with_capabilities`.
#[derive(Clone, Copy, Debug)]
pub struct QueryValidationContext<'a> {
    /// Target language grammar vocabulary.
    pub vocabulary: &'a KindVocabulary,
    /// Number of AST node kinds preceding token kinds in `vocabulary`.
    pub node_count: Count,
    /// Caller-supplied hosted relation schemas visible to Stage-2 `compare` clauses.
    pub hosted_schemas: &'a [RelationSchema],
    /// Declared allowed parameters (empty means accept any syntactically valid `param`).
    pub declared_params: &'a [ParamDefinition],
    /// Target provider's compile-time capability contract.
    pub capabilities: ProviderCapabilities,
}

/// Convenience helper validating any RyoQL query against `context` without opening any source file.
///
/// # Errors
/// Propagates any syntax, parameter, schema, provider-capability, dispatch-admissibility, or structural validation fault.
pub fn validate_query_with_capabilities(
    parser: &impl PatternServicePort,
    instruments: impl Instruments,
    source: QueryView<'_>,
    context: &QueryValidationContext<'_>,
) -> Result<ValidatedQuery, ComparePlanError> {
    let service = ComparePlanService::new(BorrowedParser(parser), instruments);
    service.validate_query_with_capabilities(
        source,
        context.vocabulary,
        context.node_count,
        context.hosted_schemas,
        context.declared_params,
        context.capabilities,
    )
}

/// Convenience helper validating any RyoQL query against `(vocabulary, hosted_schemas, declared_params)` without opening any source file.
///
/// # Errors
/// Propagates any syntax, parameter, schema, or structural validation fault.
pub fn validate_query(
    parser: &impl PatternServicePort,
    instruments: impl Instruments,
    source: QueryView<'_>,
    vocabulary: &KindVocabulary,
    node_count: Count,
    hosted_schemas: &[RelationSchema],
    declared_params: &[ParamDefinition],
) -> Result<ValidatedQuery, ComparePlanError> {
    validate_query_with_capabilities(
        parser,
        instruments,
        source,
        &QueryValidationContext {
            vocabulary,
            node_count,
            hosted_schemas,
            declared_params,
            capabilities: ProviderCapabilities {
                supported_properties: SyntaxPropertyMask::ALL,
                token_properties: SyntaxPropertyMask::ALL,
                static_name_raw_bytes: RawNameNormalization::Normalized,
                multi_valued_fields: MultiValuedFields::EMPTY,
            },
        },
    )
}

/// Borrowed adapter allowing `validate_query` to accept `&impl PatternServicePort` directly.
struct BorrowedParser<'a, P>(&'a P);

impl<P: PatternServicePort> PatternServicePort for BorrowedParser<'_, P> {
    fn parse(
        &self,
        source: QueryView<'_>,
    ) -> Result<MatchRule, ryo_ryoql::pattern::types::PatternError> {
        self.0.parse(source)
    }

    fn parse_program(
        &self,
        source: QueryView<'_>,
    ) -> Result<QueryProgram, ryo_ryoql::pattern::types::PatternError> {
        self.0.parse_program(source)
    }
}

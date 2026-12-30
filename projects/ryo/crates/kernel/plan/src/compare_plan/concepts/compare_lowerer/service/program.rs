//! Program-level declaration validation, full multi-stage lowering, and static `ValidatedQuery` summary.

use super::super::super::super::errors::ComparePlanError;
use super::super::super::super::types::{
    ComparePlan, ComparePredicate, ParamValue, ParameterBindings, QueryPlan, RelationSchema,
    StageOneMatch, ValidatedQuery,
};
use super::super::constants::VALIDATION_DUMMY_TEXT;
use super::super::schema::PlanTextSlice;
use super::CompareLowererService;
use super::{admit, lower_plan, regex_check, substitute};
use crate::pattern_lower::interface::PatternLowerServicePort;
use crate::pattern_plan::types::{MatchPlan, PatternFault};
use instrumentation::Instruments;
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{ConstValue, MatchRule, ParamDefinition, ParamType, QueryProgram};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;

/// Build dummy typed `ParameterBindings` for static `validate_program` checks without runtime values.
fn build_validation_bindings(
    program_params: &[ParamDefinition],
    declared_params: &[ParamDefinition],
) -> Result<ParameterBindings, ComparePlanError> {
    let mut allowed: BTreeMap<PlanTextSlice<'_>, ParamType> = BTreeMap::new();
    let mut dup_decl = ControlFlow::Continue(());
    for decl in declared_params {
        if allowed
            .insert(PlanTextSlice(decl.name.as_ref()), decl.param_type)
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
        .map(|param| {
            if !allowed.is_empty() {
                let Some(&expected_type) = allowed.get(&PlanTextSlice(param.name.as_ref())) else {
                    return Err(ComparePlanError::UndeclaredParam(param.name.clone()));
                };
                if expected_type != param.param_type {
                    return Err(ComparePlanError::ParamTypeMismatch(param.name.clone()));
                }
            }
            let dummy = match param.param_type {
                ParamType::Text => ParamValue::Text(WordText::from(VALIDATION_DUMMY_TEXT)),
                ParamType::Number => ParamValue::Number(Integer::from(1_i64)),
                ParamType::TextList => {
                    ParamValue::TextList(vec![WordText::from(VALIDATION_DUMMY_TEXT)])
                }
                ParamType::NumberList => ParamValue::NumberList(vec![Integer::from(1_i64)]),
            };
            Ok((param.name.clone(), dummy))
        })
        .collect::<Result<BTreeMap<_, _>, ComparePlanError>>()?;
    Ok(ParameterBindings(entries))
}

/// Validate shared `pattern`, `step`, and `const` declarations in a substituted `QueryProgram`.
fn validate_program_decls(program: &QueryProgram) -> Result<(), ComparePlanError> {
    let mut declarations = FxHashSet::with_hasher(FxBuildHasher);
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
    let mut unresolved_const = ControlFlow::Continue(());
    for constant in &program.consts {
        match &constant.value {
            ConstValue::Words(words) => {
                if words.is_empty() {
                    return Err(ComparePlanError::Pattern(PatternFault::Element));
                }
            }
            ConstValue::Tuples(rows) => {
                let Some(first) = rows.first() else {
                    return Err(ComparePlanError::Pattern(PatternFault::Element));
                };
                if first.len() < 2_usize {
                    return Err(ComparePlanError::Pattern(PatternFault::Element));
                }
            }
            ConstValue::Param(name) => {
                unresolved_const = ControlFlow::Break(name);
                break;
            }
        }
    }
    if let ControlFlow::Break(name) = unresolved_const {
        return Err(ComparePlanError::Pattern(PatternFault::Definition(
            name.clone(),
        )));
    }
    for (arity, row) in program
        .consts
        .iter()
        .map(|constant| match &constant.value {
            ConstValue::Tuples(rows) => (rows.first().map_or(0_usize, Vec::len), rows.as_slice()),
            ConstValue::Words(_) | ConstValue::Param(_) => (0_usize, &[][..]),
        })
        .flat_map(|(arity, rows)| rows.iter().map(move |row| (arity, row)))
    {
        if row.len() != arity {
            return Err(ComparePlanError::Pattern(PatternFault::Element));
        }
    }
    Ok(())
}

/// Collect unique relation names referenced anywhere in a `ComparePlan` in deterministic order.
fn collect_referenced_relations(compare_plan: &ComparePlan) -> Vec<WordText> {
    let mut seen: BTreeSet<PlanTextSlice<'_>> = BTreeSet::new();
    let mut out: Vec<&WordText> = Vec::with_capacity(compare_plan.clauses.len());
    let mut pred_stack: Vec<&ComparePredicate> = Vec::with_capacity(compare_plan.clauses.len());
    for binding in compare_plan
        .clauses
        .iter()
        .flat_map(|clause| &clause.bindings)
    {
        if seen.insert(PlanTextSlice(binding.relation.as_ref())) {
            out.push(&binding.relation);
        }
    }
    pred_stack.extend(
        compare_plan
            .clauses
            .iter()
            .rev()
            .map(|clause| &clause.predicate),
    );
    while let Some(cur) = pred_stack.pop() {
        match cur {
            ComparePredicate::True | ComparePredicate::Compare(_) => {}
            ComparePredicate::And(lhs, rhs) | ComparePredicate::Or(lhs, rhs) => {
                pred_stack.push(rhs);
                pred_stack.push(lhs);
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
                if seen.insert(PlanTextSlice(relation.as_ref())) {
                    out.push(relation);
                }
                pred_stack.push(predicate);
            }
            ComparePredicate::Cyclic { edge_relation, .. } => {
                if seen.insert(PlanTextSlice(edge_relation.as_ref())) {
                    out.push(edge_relation);
                }
            }
        }
    }
    out.into_iter().cloned().collect()
}

impl<PL, I> CompareLowererService<PL, I>
where
    PL: PatternLowerServicePort,
    I: Instruments,
{
    /// Lower and validate a Stage-1 `MatchPlan` from `rule` via `self.pattern_lowerer`.
    fn lower_and_admit_match_rule(
        &self,
        rule: &MatchRule,
        vocabulary: &KindVocabulary,
        node_count: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, ComparePlanError> {
        let lowered_match =
            self.pattern_lowerer
                .lower_rule(rule, vocabulary, node_count, capabilities)?;
        regex_check::validate_match_clause_regexes(&lowered_match.first)?;
        drop(admit::admit_match_clause(
            &lowered_match.first,
            capabilities,
        )?);
        for alt in &lowered_match.alternatives {
            regex_check::validate_match_clause_regexes(alt)?;
            drop(admit::admit_match_clause(alt, capabilities)?);
        }
        Ok(lowered_match)
    }

    /// Lower a substituted `QueryProgram` into Stage-1 match, Stage-1 extract, and Stage-2 compare plans.
    fn lower_substituted_program(
        &self,
        substituted: QueryProgram,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        capabilities: ProviderCapabilities,
    ) -> Result<QueryPlan, ComparePlanError> {
        let match_plan = if let Some((first, rest)) = substituted.match_clauses.split_first() {
            let rule = MatchRule {
                params: Vec::new(),
                patterns: substituted.patterns.clone(),
                steps: substituted.steps.clone(),
                consts: substituted.consts.clone(),
                first: first.clone(),
                alternatives: rest.to_vec(),
            };
            let lowered_match =
                self.lower_and_admit_match_rule(&rule, vocabulary, node_count, capabilities)?;
            StageOneMatch::Present(Box::new(lowered_match))
        } else {
            StageOneMatch::Absent
        };
        let extract_plan = self.lower_extract_plan(
            &substituted,
            vocabulary,
            node_count,
            hosted_schemas,
            capabilities,
        )?;
        let compare_plan = lower_plan::lower_compare_plan(
            substituted.compare_clauses,
            substituted.consts.as_slice(),
            hosted_schemas,
            extract_plan.schemas.as_slice(),
        )?;
        Ok(QueryPlan {
            match_plan,
            extract_plan,
            compare_plan,
        })
    }

    /// Substitute static `bindings` and lower a parsed `QueryProgram` into a full `QueryPlan`.
    pub(super) fn plan_program_impl(
        &self,
        parsed: QueryProgram,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        bindings: &ParameterBindings,
        capabilities: ProviderCapabilities,
    ) -> Result<QueryPlan, ComparePlanError> {
        let substituted = substitute::substitute_program(parsed, bindings)?;
        validate_program_decls(&substituted)?;
        self.lower_substituted_program(
            substituted,
            vocabulary,
            node_count,
            hosted_schemas,
            capabilities,
        )
    }

    /// Substitute static `bindings` and lower a Stage-1 `match` program directly into a `MatchPlan`.
    pub(super) fn lower_match_only_impl(
        &self,
        parsed: QueryProgram,
        vocabulary: &KindVocabulary,
        node_count: Count,
        bindings: &ParameterBindings,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, ComparePlanError> {
        let substituted = substitute::substitute_program(parsed, bindings)?;
        let mut clauses = substituted.match_clauses.into_iter();
        let Some(first) = clauses.next() else {
            return Err(ComparePlanError::MissingMatchClause);
        };
        let rule = MatchRule {
            params: Vec::new(),
            patterns: substituted.patterns,
            steps: substituted.steps,
            consts: substituted.consts,
            first,
            alternatives: clauses.collect(),
        };
        self.lower_and_admit_match_rule(&rule, vocabulary, node_count, capabilities)
    }

    /// Statically validate a parsed `QueryProgram` and produce a `ValidatedQuery` summary.
    pub(super) fn validate_program_impl(
        &self,
        parsed: QueryProgram,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        declared_params: &[ParamDefinition],
        capabilities: ProviderCapabilities,
    ) -> Result<ValidatedQuery, ComparePlanError> {
        let bindings = build_validation_bindings(parsed.params.as_slice(), declared_params)?;
        let mut substituted = substitute::substitute_program(parsed, &bindings)?;
        validate_program_decls(&substituted)?;
        let params = std::mem::take(&mut substituted.params);
        let plan = self.lower_substituted_program(
            substituted,
            vocabulary,
            node_count,
            hosted_schemas,
            capabilities,
        )?;
        let match_clauses = match &plan.match_plan {
            StageOneMatch::Absent => Count::ZERO,
            StageOneMatch::Present(mp) => Count(1_usize + mp.alternatives.len()),
        };
        let extracted_relations = plan
            .extract_plan
            .schemas
            .iter()
            .map(|schema| schema.name.clone())
            .collect();
        let referenced_relations = collect_referenced_relations(&plan.compare_plan);
        Ok(ValidatedQuery {
            params,
            match_clauses,
            extract_clauses: Count(plan.extract_plan.clauses.len()),
            compare_clauses: Count(plan.compare_plan.clauses.len()),
            extracted_relations,
            referenced_relations,
        })
    }
}

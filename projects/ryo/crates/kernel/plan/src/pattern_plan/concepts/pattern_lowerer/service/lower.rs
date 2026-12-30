//! Rule-level declaration validation and `MatchPlan` lowering.

use super::super::constants::MAX_EXPANDED_BRANCHES;
use super::scans;
use super::shape;
use crate::pattern_lower::types::RuleDefs;
use crate::pattern_plan::types::{MatchPlan, PatternFault};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{ConstValue, MatchRule};
use std::ops::ControlFlow;

/// Validate declaration uniqueness and `const` value well-formedness in flat linear passes.
fn validate_rule_decls(defs: RuleDefs<'_>) -> Result<(), PatternFault> {
    let mut declarations = FxHashSet::with_hasher(FxBuildHasher);
    let mut duplicate = ControlFlow::Continue(());
    for name in defs
        .patterns
        .iter()
        .map(|def| &def.name)
        .chain(defs.steps.iter().map(|def| &def.name))
        .chain(defs.consts.iter().map(|def| &def.name))
    {
        if !declarations.insert(name) {
            duplicate = ControlFlow::Break(name);
            break;
        }
    }
    if let ControlFlow::Break(name) = duplicate {
        return Err(PatternFault::Duplicate(name.clone()));
    }
    let mut unresolved_param = ControlFlow::Continue(());
    for constant in defs.consts {
        match &constant.value {
            ConstValue::Words(words) if words.is_empty() => return Err(PatternFault::Element),
            ConstValue::Tuples(rows) => {
                let Some(first_row) = rows.first() else {
                    return Err(PatternFault::Element);
                };
                if first_row.len() < 2_usize {
                    return Err(PatternFault::Element);
                }
            }
            ConstValue::Param(name) => {
                unresolved_param = ControlFlow::Break(name);
                break;
            }
            ConstValue::Words(_) => {}
        }
    }
    if let ControlFlow::Break(name) = unresolved_param {
        return Err(PatternFault::Definition(name.clone()));
    }
    let inconsistent_arity = defs
        .consts
        .iter()
        .filter_map(|constant| match &constant.value {
            ConstValue::Tuples(rows) => {
                Some((rows.first().map_or(0_usize, Vec::len), rows.as_slice()))
            }
            ConstValue::Words(_) | ConstValue::Param(_) => None,
        })
        .flat_map(|(expected, rows)| rows.iter().map(move |row| (expected, row.len())))
        .any(|(expected, actual)| actual != expected);
    if inconsistent_arity {
        return Err(PatternFault::Element);
    }
    Ok(())
}

/// Lower a parsed structural `MatchRule` into a vocabulary-bound `MatchPlan`.
pub(super) fn lower_rule(
    rule: &MatchRule,
    vocabulary: &KindVocabulary,
    node_count: Count,
    capabilities: ProviderCapabilities,
) -> Result<MatchPlan, PatternFault> {
    let defs = RuleDefs {
        patterns: rule.patterns.as_slice(),
        steps: rule.steps.as_slice(),
        consts: rule.consts.as_slice(),
    };
    validate_rule_decls(defs)?;
    let mut clauses = Vec::with_capacity(1 + rule.alternatives.len());
    for written in std::iter::once(&rule.first).chain(&rule.alternatives) {
        let bound = shape::bind_clause_set(
            defs,
            written,
            &[],
            vocabulary,
            node_count,
            capabilities.multi_valued_fields,
        )?;
        if clauses.len() + bound.len() > MAX_EXPANDED_BRANCHES {
            return Err(PatternFault::Range);
        }
        clauses.extend(bound.into_iter().map(|item| item.matcher));
    }
    let mut iter = clauses.into_iter();
    let first_clause = iter.next().ok_or(PatternFault::Element)?;
    let plan = MatchPlan {
        first: first_clause,
        alternatives: iter.collect(),
    };
    for clause in std::iter::once(&plan.first).chain(&plan.alternatives) {
        scans::check_clause_scans(clause, vocabulary, capabilities.multi_valued_fields)?;
    }
    Ok(plan)
}

//! The `planning` service: free functions named by verb that turn a placement into the lint calls of a check, with no IO and no
//! ports. Each rule entry of each scope is applied with its params resolved (`applications`); the releases whose
//! applications are apart are handed whole (`carrying`), the others matched here (`applying`); the built-in rules are
//! `built_ins`', and the answer is read back by `answering`.

use std::collections::BTreeSet;

use super::types::{RuleMatch, RulePattern};
use crate::domain::applying::service::{handed_reach, matched_rules};
use crate::domain::built_ins::service::{comments, compared, conditions, imports};
use crate::domain::carrying::service::carried;
use crate::domain::carrying::types::CarriedSplit;
use crate::domain::globs::service::counted;
use tastemaker_values::domain::applications::constants::{EVALUATED_CHECKS, PLACING_SEPARATOR};
use tastemaker_values::domain::applications::service::{
    known, loaded, parameters, placed_rows, rule_params,
};
use tastemaker_values::domain::applications::types::{
    Carried, Compilers, LintRuleId, Plan, PlannedRule, Purpose, Rendering,
};
use tastemaker_values::domain::closing::types::Closings;
use tastemaker_values::domain::definitions::types::LoadedWorkspace;
use tastemaker_values::domain::entries::service::{identity, rule_release};
use tastemaker_values::domain::entries::types::{Count, RuleEntry};
use tastemaker_values::domain::findings::constants::{
    DELETE, FORMAT, IGNORE, PARAMS, QUERY, TASTEMAKER, TEMPLATE, UNKNOWN,
};
use tastemaker_values::domain::findings::service::{check_id, of_rule, printed};
use tastemaker_values::domain::findings::types::{Finding, FindingRule, RuleId, RuleText};
use tastemaker_values::domain::imports::constants::{IMPORTS, WORKSPACE_FILE};
use tastemaker_values::domain::packages::service::release_id;
use tastemaker_values::domain::packages::types::DefinitionKind;
use tastemaker_values::domain::paths::types::RepoPath;
use tastemaker_values::domain::placement::errors::PlacementError;
use tastemaker_values::domain::placement::types::Placement;
use tastemaker_values::domain::scopes::service::composition_of;
use tastemaker_values::domain::scopes::types::{ConditionAt, ScopeIndex};

/// Every rule entry of every scope as it applies there with its params; what each entry evaluates is noted in
/// `plan` once, an entry of a spec being applied at every instance.
///
/// # Errors
///
/// `Unloaded` when an entry names a rule that was not loaded.
fn applications<'w>(
    workspace: &'w LoadedWorkspace,
    placement: &Placement,
    plan: &mut Plan,
) -> Result<Vec<Carried<'w>>, PlacementError> {
    let mut applications = Vec::new();
    let mut noted: std::collections::HashSet<*const RuleEntry> = std::collections::HashSet::new();
    for (index, scope) in placement.scopes.iter().enumerate() {
        let composition = composition_of(workspace, &scope.composition);
        for entry in &composition.rules {
            let release = rule_release(entry);
            let rule = loaded(workspace, entry, &release)?;
            if noted.insert(std::ptr::from_ref(entry)) {
                let id = release_id(&release);
                for check in EVALUATED_CHECKS {
                    let _: bool = plan.evaluated.insert(check_id(&id.0, check));
                }
                let entry_identity = identity(&entry.header, DefinitionKind::Rule, &entry.rule);
                let _: bool = plan.evaluated.insert(check_id(&entry_identity, PARAMS));
            }
            let Some(params) = rule_params(&mut plan.findings, scope, entry, &rule.params) else {
                continue;
            };
            applications.push(Carried {
                scope: ScopeIndex(index),
                entry,
                release,
                params,
            });
        }
    }
    Ok(applications)
}

/// The plan of `workspace` placed as `placement`: the rules, the conditions and the built-in comments rule of the one
/// lint call, rooted at `base`, with what placement found and every check that ran. The ids of its rules are pairwise
/// distinct: a definition planned once keeps its own id, and one planned more than once, at other versions or with other
/// params, is told apart by both.
///
/// # Errors
///
/// `Selector` when an entry's paths do not compile, `Unloaded` when an entry names a rule that was not loaded.
pub fn plan(
    workspace: &LoadedWorkspace,
    placement: &Placement,
    base: RepoPath,
    matching: Compilers<'_>,
) -> Result<Plan, PlacementError> {
    let mut plan = Plan {
        workspace: workspace.section.name.clone(),
        base,
        findings: placement.findings.clone(),
        counts: placement.counts.clone(),
        pairs: placement.pairs.clone(),
        evaluated: placement.evaluated.clone(),
        excluded: placement.excluded.clone(),
        closings: placement.closings.clone(),
        files: workspace.files.clone(),
        anchors: placement
            .scopes
            .iter()
            .map(|scope| scope.anchor.clone())
            .collect(),
        known: workspace
            .rules
            .keys()
            .map(|release| RuleId(release_id(release).0.into()))
            .collect(),
        ..Plan::default()
    };
    let known = known(workspace, placement);
    let applications = applications(workspace, placement, &mut plan)?;
    let CarriedSplit { handed, matched } = carried(
        placement,
        &applications,
        &known,
        matching.compile,
        &plan.base,
    )?;
    handed_reach(
        workspace,
        placement,
        &applications,
        &handed,
        &known,
        matching,
        &mut plan,
    )?;
    let matched = matched_rules(workspace, placement, &matched, &known, matching, &mut plan)?;
    let planned = handed.into_iter().chain(matched).collect::<Vec<_>>();
    // How many planned rules each definition is, whatever their versions and params.
    let mut placings = std::collections::BTreeMap::<String, usize>::new();
    for rule in &planned {
        *placings.entry(release_id(&rule.release).0).or_default() += 1;
    }
    for rule in &planned {
        let Some(loaded) = workspace.rules.get(&rule.release) else {
            let release = release_id(&rule.release).0;
            return Err(PlacementError::Unloaded {
                entry: release.clone(),
                release,
            });
        };
        // A rule is the lint call's by its definition's own id; a definition placed at other versions or with other params
        // is told apart by its version and what it is placed with, never by where in the plan it falls.
        let release = release_id(&rule.release).0;
        let id = if placings.get(&release) == Some(&1) {
            LintRuleId(release.into())
        } else {
            let mut hasher = std::hash::DefaultHasher::new();
            std::hash::Hash::hash(
                &format!("{:?} {:?}", rule.release.version, rule.params),
                &mut hasher,
            );
            LintRuleId(
                format!(
                    "{release}{PLACING_SEPARATOR}{:016x}",
                    std::hash::Hasher::finish(&hasher)
                )
                .into(),
            )
        };
        let rule = rule.clone();
        plan.rules.push(PlannedRule {
            id: id.clone(),
            query: loaded.query.clone(),
            parameters: parameters(loaded, rule.params),
            include: rule.include,
            exclude: rule.exclude,
        });
        drop(plan.purposes.insert(
            id,
            Purpose::Rule(Rendering {
                rule: RuleId(release_id(&rule.release).0.into()),
                diagnostic: loaded.diagnostic.clone(),
            }),
        ));
    }
    let governed = counted(&workspace.files);
    conditions(
        workspace,
        placement,
        &mut plan,
        &known,
        matching.compile,
        &governed,
    )?;
    comments(&mut plan);
    imports(&mut plan, workspace, placement);
    plan.placed = placed_rows(workspace, placement, &plan.base);
    Ok(plan)
}

/// Whether `id` matches `pattern`: exact equality or trailing `/<pattern>`.
pub(crate) fn matches_pattern(id: &RuleText, pattern: RulePattern<'_>) -> RuleMatch {
    if !pattern.0.is_empty()
        && (&*id.0 == pattern.0
            || id
                .0
                .strip_suffix(pattern.0)
                .is_some_and(|prefix| prefix.ends_with('/')))
    {
        RuleMatch::Selected
    } else {
        RuleMatch::Skipped
    }
}

/// Whether `rule`'s printed id matches any pattern in `patterns` (or all when `patterns` is empty).
pub(crate) fn rule_selected(rule: &FindingRule, patterns: &[RulePattern<'_>]) -> RuleMatch {
    if patterns.is_empty() {
        return RuleMatch::Selected;
    }
    let id = printed(rule);
    if patterns
        .iter()
        .any(|pattern| matches_pattern(&id, *pattern) == RuleMatch::Selected)
    {
        RuleMatch::Selected
    } else {
        RuleMatch::Skipped
    }
}

/// Every rule and built-in check configured in `plan`, plus loading findings and workspace checks.
pub(crate) fn configured(plan: &Plan, findings: &[Finding]) -> BTreeSet<FindingRule> {
    let mut all = plan.evaluated.clone();
    let _: bool = all.insert(check_id(TASTEMAKER, IGNORE));
    let _: bool = all.insert(check_id(TASTEMAKER, DELETE));
    let _: bool = all.insert(check_id(TASTEMAKER, FORMAT));
    for rule in &plan.known {
        let _: bool = all.insert(of_rule(rule.clone()));
        let _: bool = all.insert(check_id(&rule.0, QUERY));
    }
    for contract in &plan.contracts {
        let _: bool = all.insert(check_id(&contract.identity.0, TEMPLATE));
        let _: bool = all.insert(check_id(&contract.identity.0, UNKNOWN));
    }
    for check in plan.imports.iter().flat_map(|scope| &scope.checks) {
        let _: bool = all.insert(check_id(&check.identity.0, IMPORTS));
    }
    if !plan.imports.is_empty() {
        let _: bool = all.insert(check_id(WORKSPACE_FILE, UNKNOWN));
    }
    for purpose in plan.purposes.values() {
        if let Purpose::Condition { identity, .. } = purpose {
            let _: bool = all.insert(check_id(&identity.0, UNKNOWN));
            let _: bool = all.insert(check_id(&identity.0, QUERY));
        }
    }
    all.extend(plan.counts.iter().map(|check| check.rule.clone()));
    all.extend(
        plan.pairs
            .iter()
            .flat_map(|pair| pair.findings.iter().map(|finding| finding.rule.clone())),
    );
    all.extend(
        plan.findings
            .iter()
            .chain(findings)
            .map(|finding| finding.rule.clone()),
    );
    all
}

/// Whether a placed rule in `rendering` must run under `patterns`.
fn user_rule_selected(rendering: &Rendering, patterns: &[RulePattern<'_>]) -> RuleMatch {
    if rule_selected(&of_rule(rendering.rule.clone()), patterns) == RuleMatch::Selected
        || rule_selected(&check_id(&rendering.rule.0, UNKNOWN), patterns) == RuleMatch::Selected
        || rule_selected(&check_id(&rendering.rule.0, QUERY), patterns) == RuleMatch::Selected
    {
        RuleMatch::Selected
    } else {
        RuleMatch::Skipped
    }
}

/// Conditions referenced by retained counts or pairs in `plan`.
fn needed_conditions(plan: &Plan) -> BTreeSet<ConditionAt> {
    let from_counts = plan.counts.iter().filter_map(|check| match &check.count {
        Count::When { condition, .. } => Some(ConditionAt {
            scope: check.scope,
            condition: condition.clone(),
        }),
        Count::Exactly(_) | Count::Range { .. } => None,
    });
    let from_pairs = plan.pairs.iter().filter_map(|pair| match &pair.count {
        Count::When { condition, .. } => Some(ConditionAt {
            scope: pair.scope,
            condition: condition.clone(),
        }),
        Count::Exactly(_) | Count::Range { .. } => None,
    });
    from_counts.chain(from_pairs).collect()
}

/// Narrows `plan` and `findings` before running ryo so only matched rules, contracts, imports,
/// counts, pairs, closings, and needed conditions execute. Skips narrowing when `tastemaker#ignore`
/// is selected (unused-ignore detection depends on the full plan) and always retains the built-in
/// comments rule so in-source ignores and doc-comment line positioning remain exact. Leaves
/// `plan.known` and `plan.evaluated` intact.
pub(crate) fn narrow(plan: &mut Plan, findings: &mut Vec<Finding>, patterns: &[RulePattern<'_>]) {
    if patterns.is_empty()
        || rule_selected(&check_id(TASTEMAKER, IGNORE), patterns) == RuleMatch::Selected
    {
        return;
    }
    plan.counts
        .retain(|check| rule_selected(&check.rule, patterns) == RuleMatch::Selected);
    for pair in &mut plan.pairs {
        pair.findings
            .retain(|finding| rule_selected(&finding.rule, patterns) == RuleMatch::Selected);
    }
    plan.pairs.retain(|pair| !pair.findings.is_empty());
    let needs_closings = plan
        .closings
        .evaluated
        .iter()
        .any(|rule| rule_selected(rule, patterns) == RuleMatch::Selected);
    if !needs_closings {
        plan.closings = Closings::default();
    }
    let conditions = needed_conditions(plan);
    let needs_import_unknown = !plan.imports.is_empty()
        && rule_selected(&check_id(WORKSPACE_FILE, UNKNOWN), patterns) == RuleMatch::Selected;
    for scope in &mut plan.imports {
        scope.checks.retain(|check| {
            rule_selected(&check_id(&check.identity.0, IMPORTS), patterns) == RuleMatch::Selected
        });
    }
    plan.imports.retain(|scope| !scope.checks.is_empty());
    let needs_imports = !plan.imports.is_empty() || needs_import_unknown;
    let kept_contracts = std::mem::take(&mut plan.contracts)
        .into_iter()
        .filter(|contract| {
            rule_selected(&check_id(&contract.identity.0, TEMPLATE), patterns)
                == RuleMatch::Selected
                || rule_selected(&check_id(&contract.identity.0, UNKNOWN), patterns)
                    == RuleMatch::Selected
        })
        .collect::<Vec<_>>();
    plan.rules.retain(|rule| match plan.purposes.get(&rule.id) {
        Some(Purpose::Rule(rendering)) => {
            user_rule_selected(rendering, patterns) == RuleMatch::Selected
        }
        Some(Purpose::Condition {
            scope,
            name,
            identity,
        }) => {
            conditions.contains(&ConditionAt {
                scope: *scope,
                condition: name.clone(),
            }) || rule_selected(&check_id(&identity.0, UNKNOWN), patterns) == RuleMatch::Selected
                || rule_selected(&check_id(&identity.0, QUERY), patterns) == RuleMatch::Selected
        }
        Some(Purpose::Imports(_)) => needs_imports,
        Some(Purpose::Comments) => true,
        Some(Purpose::Declarations(_)) | None => false,
    });
    let active: BTreeSet<LintRuleId> = plan.rules.iter().map(|rule| rule.id.clone()).collect();
    plan.purposes.retain(|id, _| active.contains(id));
    compared(plan, kept_contracts);
    plan.findings
        .retain(|finding| rule_selected(&finding.rule, patterns) == RuleMatch::Selected);
    findings.retain(|finding| rule_selected(&finding.rule, patterns) == RuleMatch::Selected);
}

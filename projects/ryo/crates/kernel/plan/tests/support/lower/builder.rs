//! Construct worker bindings and comparison rows from lowered plans and intermediate graph steps.

use instrumentation::Off;
use ryo_operators::StepScope;
use ryo_plan::{
    lower::types::{BindingNumber, BindingSlice, Plan, RelationSource, RuleEmit, WorkerRule},
    partition::types::{RuleCut, RuleSlice},
};
use ryo_replay::{OracleChecks, ReplayError};
use ryo_table::table::types::Count;

/// Format a [`RuleCut`] deterministically for oracle verification.
pub(crate) fn format_cut(cut: &RuleCut) -> String {
    match cut {
        RuleCut::FileLocal => String::from("file-local"),
        RuleCut::ProjectOnly => String::from("project-only"),
        RuleCut::Split(split) => format!("split:{}", split.crossing.len()),
    }
}

/// Format a [`RuleSlice`] deterministically for oracle verification.
pub(crate) fn format_slice(slice: &RuleSlice) -> String {
    match slice {
        RuleSlice::Sliced(sliced) => format!("sliced:{}", sliced.relations.len()),
        RuleSlice::Unsliced => String::from("unsliced"),
    }
}

/// Format a [`RelationSource`] tag deterministically for oracle verification.
pub(crate) const fn format_relation_source(source: RelationSource) -> &'static str {
    match source {
        RelationSource::Catalog(_) => "catalog",
        RelationSource::Declared => "declared",
        RelationSource::Hosted(_) => "hosted",
        RelationSource::Observation(_) => "observation",
    }
}

/// Build dense worker rule bindings and local step counts for every planned rule in `plan`.
pub(crate) fn build_worker_rules(plan: &Plan) -> (Vec<WorkerRule>, Vec<usize>) {
    let mut worker_rules = Vec::with_capacity(plan.rules.len());
    let mut step_counts = Vec::with_capacity(plan.rules.len());
    for (index, rule) in plan.rules.iter().enumerate() {
        worker_rules.push(WorkerRule {
            rule: rule.rule,
            given: Vec::new(),
            binding: BindingNumber(Count::from(index)),
            slice: BindingSlice::Ordinary,
        });
        step_counts.push(rule.steps.len());
    }
    (worker_rules, step_counts)
}

/// Format all deterministic `SUMMARY`, `RULE`, and `RELATION` oracle rows for a [`Plan`].
pub(crate) fn lower_rows(plan: &Plan, rule_ids: &[String]) -> Vec<String> {
    let mut rows = Vec::new();
    rows.push(format!(
        "SUMMARY\tplanned={}\tunplanned={}\trelations={}",
        plan.rules.len(),
        plan.unplanned.len(),
        plan.relations.len(),
    ));
    for rule in &plan.rules {
        let ordinal = u32::from(rule.rule);
        let index = usize::try_from(ordinal).unwrap_or(usize::MAX);
        let name = rule_ids.get(index).map_or("unknown", String::as_str);
        let emit = match &rule.emit {
            RuleEmit::Unwritten => String::from("none"),
            RuleEmit::Written(written) => usize::from(written.step).to_string(),
        };
        rows.push(format!(
            "RULE\t{ordinal}\t{name}\tsteps={}\temit={emit}\tcut={}\tslice={}",
            rule.steps.len(),
            format_cut(&rule.cut),
            format_slice(&rule.slice),
        ));
    }
    rows.extend(relation_rows(&plan.relations));
    rows
}

/// Render the same ordered declarations before and after lowering.
pub(crate) fn relation_rows(relations: &[ryo_plan::lower::types::PlanRelation]) -> Vec<String> {
    relations
        .iter()
        .enumerate()
        .map(|(index, relation)| {
            format!(
                "RELATION\t{index}\t{}\t{}",
                relation.name.as_ref(),
                format_relation_source(relation.source),
            )
        })
        .collect()
}

/// Format the admitted rule's cut, slicing decision and observed step scopes.
pub(crate) fn partition_rows(plan: &Plan, rule_ids: &[String]) -> Vec<String> {
    let mut found = Vec::with_capacity(plan.rules.len());
    for rule in &plan.rules {
        let ordinal = u32::from(rule.rule);
        let index = usize::try_from(ordinal).unwrap_or(usize::MAX);
        let name = rule_ids.get(index).map_or("unknown", String::as_str);
        let mut per_file = 0_usize;
        let mut cross_file = 0_usize;
        for scope in &rule.scopes {
            match scope {
                StepScope::PerFile => per_file += 1_usize,
                StepScope::CrossFile => cross_file += 1_usize,
            }
        }
        found.push(format!(
            "PARTITION\t{ordinal}\t{name}\tcut={}\tslice={}\tscopes={per_file}:{cross_file}",
            format_cut(&rule.cut),
            format_slice(&rule.slice),
        ));
    }
    found
}

/// The unique id allows the helper to disappear. Columns must name the base and share one alias.
pub(crate) fn verify_scan(
    check_name: &str,
    prefix: &str,
    expected: &[String],
    steps: &[ryo_operators::OperatorCall],
    checks: &mut OracleChecks,
) {
    use ryo_operators::compare::service::expression;
    use ryo_operators::operator_catalog::service::items;
    use ryo_operators::{
        Comparator, OperatorCall, PlanConstant, PlanExpression, RowCondition, SelectedColumns,
        SourceAlias,
    };
    let mut found = Vec::new();
    if let [OperatorCall::Base(_), OperatorCall::Select(scan)] = steps
        && let [source] = scan.sources.as_slice()
        && let SourceAlias::Written(alias) = &source.alias
        && let SelectedColumns::Items(selected) = &scan.columns
        && let RowCondition::Tested(cond) = &scan.condition
        && let PlanExpression::Compare(test) = expression(cond)
        && test.comparator == Comparator::Equal
        && let PlanExpression::Column(col) = test.left.as_ref()
        && col.alias == source.alias
        && let PlanExpression::Literal(PlanConstant::Text(kind)) = test.right.as_ref()
    {
        let names = items(selected)
            .iter()
            .filter_map(|item| {
                let PlanExpression::Column(column) = &item.value else {
                    return None;
                };
                (column.alias == source.alias && column.column == item.name)
                    .then_some(column.column.as_ref())
            })
            .collect::<Vec<_>>();
        if names.len() == items(selected).len() {
            found.push(format!(
                "{prefix}\tsource={}\talias={}\tcolumns={}\t{}={}",
                usize::from(source.step),
                alias.as_ref(),
                names.join(","),
                col.column.as_ref(),
                kind.as_ref()
            ));
        }
    }
    matches_rows(checks, check_name, expected, &found);
}

/// Equal select payloads must share the same interned storage.
pub(crate) fn verify_shared(expected: &[String], actual: &Plan, checks: &mut OracleChecks) {
    use ryo_operators::compare::service::expression;
    use ryo_operators::operator_catalog::service::items;
    use ryo_operators::{OperatorCall, RowCondition, SelectedColumns};
    let mut found = Vec::new();
    if let [left, right] = actual.rules.as_slice()
        && let [OperatorCall::Base(_), OperatorCall::Select(unfolded)] = left.steps.as_slice()
        && let [OperatorCall::Base(_), OperatorCall::Select(direct)] = right.steps.as_slice()
        && let (RowCondition::Tested(unfolded_test), RowCondition::Tested(direct_test)) =
            (&unfolded.condition, &direct.condition)
        && let (SelectedColumns::Items(unfolded_columns), SelectedColumns::Items(direct_columns)) =
            (&unfolded.columns, &direct.columns)
        && std::ptr::eq(expression(unfolded_test), expression(direct_test))
        && std::ptr::eq(items(unfolded_columns), items(direct_columns))
    {
        let names = items(unfolded_columns)
            .iter()
            .map(|item| item.name.as_ref())
            .collect::<Vec<_>>()
            .join(",");
        found.push(format!("SHARED\tcolumns={names}\tpredicate=shared"));
    }
    matches_rows(checks, "shared-payloads", expected, &found);
}

/// Find filtered scans in the prepared graph after the worker merge.
pub(crate) fn verify_widening(
    expected: &[String],
    graph: &ryo_operators::prepare::types::OwnedLogicalProgram,
    checks: &mut OracleChecks,
) {
    use ryo_operators::prepare::service::{
        borrow_owned_lists, build_borrowed_logical, call, node_count, shape,
    };
    use ryo_operators::{OperatorCall, PlanNodeId, Prepare as _, RowCondition};
    let lists = borrow_owned_lists(graph);
    let program = build_borrowed_logical(graph, &lists);
    let prepare = ryo_operators::PrepareService::new(
        ryo_operators::KernelsService::new(
            &ryo_operators::OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            ryo_operators::CompareService::new(ryo_operators::FunctionItems::all(), Off),
            ryo_symbols::factory::new(Off),
            Off,
        ),
        ryo_symbols::factory::new(Off),
        Off,
    );
    let mut dict = ryo_symbols::intern::interface::InternServicePort::layer(
        &ryo_symbols::factory::new(Off),
        &ryo_symbols::lookup::types::FrozenDictionary::default(),
    );
    let mut found = Vec::new();
    if let Ok(prepared) = prepare.prepare(&program, &[], &mut dict) {
        for index in 0..usize::from(node_count(&prepared)) {
            let id = PlanNodeId::from(u32::try_from(index).unwrap_or(u32::MAX));
            if let OperatorCall::Select(scan) = call(&prepared, id)
                && scan.sources.len() == 1
                && matches!(scan.condition, RowCondition::Tested(_))
            {
                let names = shape(&prepared, id)
                    .as_ref()
                    .iter()
                    .map(|column| column.name.as_ref())
                    .collect::<Vec<_>>()
                    .join(",");
                found.push(format!("WIDENED\tcolumns={names}"));
            }
        }
    }
    matches_rows(checks, "widened-scans", expected, &found);
}

/// Record an ordered-line oracle check without using debug formatting.
pub(crate) fn matches_rows(
    checks: &mut OracleChecks,
    name: &str,
    wanted: &[String],
    found: &[String],
) {
    checks.check(
        name,
        if wanted == found {
            Ok(())
        } else {
            Err(ReplayError::new(format!(
                "expected [{}], observed [{}]",
                wanted.join(" | "),
                found.join(" | ")
            )))
        },
    );
}

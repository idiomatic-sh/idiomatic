//! Deterministic oracle formatters and replay for pack expansion step and relation counts.

use crate::suites::kind_check::{
    CorpusInputs, Environment, expected_lines, load_inputs, matches_rows, service,
};
use instrumentation::{Instruments, Off};
use ryo_operators::{OperatorCatalogService, StepScope};
use ryo_plan::ExpansionService;
use ryo_plan::{
    BindingNumber, BindingSlice, Lower as _, LowerRequest, LowerService, Plan, RelationSource,
    RuleCut, RuleEmit, RuleSlice, WorkerRule,
};
use ryo_relations::CatalogService;
use ryo_replay::RecordingKit;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_table::Count;
use std::marker::PhantomData;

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
fn relation_rows(relations: &[ryo_plan::lower::types::PlanRelation]) -> Vec<String> {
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

/// Replay case verifying expanded rule steps and relation declarations through [`LowerService`].
pub(crate) struct ExpansionReplay<I>(PhantomData<I>);

/// Prepared state for [`ExpansionReplay`].
pub(crate) struct ExpansionInput<I>
where
    I: Instruments,
{
    /// Lowering service bound to the active recording kit.
    service: LowerService<Environment<I>>,
    /// Restored corpus pack inputs.
    inputs: CorpusInputs,
}

impl<I> ReplayCase<I> for ExpansionReplay<I>
where
    I: Instruments,
{
    const OPERATION: OperationId = OperationId::new("plan.expansion");
    type Prepared = ExpansionInput<I>;
    type Expected = Vec<String>;
    type Output<'a>
        = Plan
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = load_inputs(capture)?;
        if capture.operation_count(Self::OPERATION)? != 1_u64 {
            return Err(ReplayError::new("expected one expansion load operation"));
        }
        let expected = expected_lines(capture, "EXPANSION\t")?;
        Ok(Preparation {
            prepared: ExpansionInput {
                service: service(kit),
                inputs,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.service.lower(LowerRequest {
            packs: std::slice::from_ref(&state.inputs.pack),
            hosted: &[],
            declared: &state.inputs.declared,
            kinds: &state.inputs.kinds,
        })
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let total_rule_steps: usize = actual.rules.iter().map(|rule| rule.steps.len()).sum();
        let found = vec![format!(
            "EXPANSION\trules={}\tunplanned={}\trelations={}\ttotal_rule_steps={total_rule_steps}",
            actual.rules.len(),
            actual.unplanned.len(),
            actual.relations.len(),
        )];
        matches_rows(checks, "expansion-steps-and-relations", expected, &found);
    }
}

/// Expand the complete corpus pack before planner rewrites or partitioning.
pub(crate) struct ExpandPackReplay;

/// The pack, both roots, and their linked modules are prepared before timing.
pub(crate) struct PackInput<I> {
    /// Public expansion service with the selected recorder.
    expander: ExpansionService<CatalogService, OperatorCatalogService<Off>, I>,
    /// Corpus declarations and compiled modules.
    inputs: CorpusInputs,
}

/// The archives describe the ordered declarations and each query's output.
pub(crate) struct PackExpected {
    /// Admitted and refused root counts.
    summary: Vec<String>,
    /// Name, ordinal and source of every relation.
    relations: Vec<String>,
    /// Ordered output columns from each standalone judgment.
    headings: Vec<String>,
    /// Source names indexed by their original pack positions.
    rule_ids: Vec<String>,
}

impl ReplayCase<RecordingKit> for ExpandPackReplay {
    const OPERATION: OperationId = OperationId::new("plan.expand-pack");
    type Prepared = PackInput<RecordingKit>;
    type Expected = PackExpected;
    type Output<'a> = ryo_plan::expansion::types::ExpandedPack;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = load_inputs(capture)?;
        let headings = expected_lines(capture, "JUDGE\t")?
            .into_iter()
            .map(|line| {
                line.split('\t')
                    .filter(|field| !field.starts_with("steps="))
                    .collect::<Vec<_>>()
                    .join("\t")
            })
            .collect();
        Ok(Preparation {
            expected: PackExpected {
                summary: expected_lines(capture, "SUMMARY\t")?,
                relations: expected_lines(capture, "RELATION\t")?,
                headings,
                rule_ids: inputs.rule_ids.clone(),
            },
            prepared: PackInput {
                expander: ExpansionService::new(
                    CatalogService,
                    OperatorCatalogService::new(Off),
                    kit,
                ),
                inputs,
            },
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        expand_pack(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let summary = [format!(
            "SUMMARY\tplanned={}\tunplanned={}\trelations={}",
            actual.rules.len(),
            actual.unplanned.len(),
            actual.relations.len()
        )];
        matches_rows(checks, "expanded-roots", &expected.summary, &summary);
        let relations = relation_rows(&actual.relations);
        matches_rows(
            checks,
            "expanded-declarations",
            &expected.relations,
            &relations,
        );
        let headings = actual
            .rules
            .iter()
            .map(|rule| {
                let ordinal = usize::try_from(u32::from(rule.ordinal)).unwrap_or(usize::MAX);
                let id = expected
                    .rule_ids
                    .get(ordinal)
                    .map_or("unknown", String::as_str);
                let RuleEmit::Written(emit) = &rule.emit else {
                    return format!("missing emit for {id}");
                };
                let shape = ryo_plan::expansion::service::shape(&actual.steps, emit.step);
                let names = ryo_table::table::service::columns(shape)
                    .iter()
                    .map(|column| column.name.as_ref())
                    .collect::<Vec<_>>()
                    .join(",");
                format!("JUDGE\t{id}\theadings={names}")
            })
            .collect::<Vec<_>>();
        matches_rows(
            checks,
            "expanded-emit-columns",
            &expected.headings,
            &headings,
        );
    }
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
        ryo_operators::KernelsService::new(ryo_operators::CompareService::new(Off), Off),
        Off,
    );
    let mut dict = ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
    let mut found = Vec::new();
    if let Ok(prepared) = prepare.prepare(&program, &[], &mut dict) {
        for index in 0..usize::from(node_count(&prepared)) {
            let id = PlanNodeId::from(u32::try_from(index).unwrap_or(u32::MAX));
            if let OperatorCall::Select(scan) = call(&prepared, id)
                && scan.sources.len() == 1
                && matches!(scan.condition, RowCondition::Tested(_))
            {
                let names = ryo_table::table::service::columns(shape(&prepared, id))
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

/// Run the real expansion service with the instruments selected in preparation.
fn expand_pack<I>(state: &PackInput<I>) -> ryo_plan::expansion::types::ExpandedPack
where
    I: Instruments,
{
    use ryo_plan::expansion::interface::{Expand as _, ExpandRequest};
    state.expander.expand(ExpandRequest {
        pack: &state.inputs.pack,
        hosted: &[],
        declared: &state.inputs.declared,
        bound_observations: &[],
    })
}

/// Resolve a non-leading subject and key for the direct syntax scan.
pub(crate) struct PackOutputsReplay;

impl ReplayCase<RecordingKit> for PackOutputsReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.outputs");
    type Prepared = PackInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = ryo_plan::expansion::types::ExpandedPack;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        Ok(Preparation {
            prepared: PackInput {
                inputs: crate::suites::kind_check::control_inputs(
                    capture,
                    "controls/direct.ryoql",
                )?,
                expander: ExpansionService::new(
                    CatalogService,
                    OperatorCatalogService::new(Off),
                    kit.at_point(
                        "ryo_plan::expansion::concepts::pack::service::finish_written_program",
                    ),
                ),
            },
            expected: expected_lines(capture, "EMIT\t")?,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        expand_pack(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut found = Vec::new();
        if let ([rule], []) = (actual.rules.as_slice(), actual.unplanned.as_slice())
            && let RuleEmit::Written(emit) = &rule.emit
            && ryo_plan::expansion::service::emit(&actual.steps, rule.ordinal) == &rule.emit
        {
            let keys = emit
                .key
                .iter()
                .map(AsRef::as_ref)
                .collect::<Vec<_>>()
                .join(",");
            found.push(format!(
                "EMIT\tstep={}\tsubject={}\tcolumn={}\tkeys={keys}",
                usize::from(emit.step),
                emit.subject.as_ref(),
                u32::from(emit.subject_column)
            ));
        }
        matches_rows(checks, "resolved-output", expected, &found);
    }
}

/// Resolve a supplied parameter through the direct scan's predicate.
pub(crate) struct RuleScopesReplay;

impl ReplayCase<RecordingKit> for RuleScopesReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.rule-scope");
    type Prepared = PackInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = ryo_plan::expansion::types::ExpandedPack;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        use ryo_operators::{LiteralText, ParameterName, PlanConstant};
        let mut inputs =
            crate::suites::kind_check::control_inputs(capture, "controls/parameter.ryoql")?;
        let [rule] = inputs.pack.rules.as_mut_slice() else {
            return Err(ReplayError::new("expected one parameterized root"));
        };
        let kind = crate::suites::kind_check::text(capture, "controls/parameter.txt")?.trim();
        let parameter = ParameterName::from("wanted".to_owned());
        let value = PlanConstant::Text(LiteralText::from(kind.to_owned()));
        drop(
            rule.context
                .parameters
                .entry(rule.rule.clone())
                .or_default()
                .insert(parameter, value),
        );
        Ok(Preparation {
            prepared: PackInput {
                inputs,
                expander: ExpansionService::new(
                    CatalogService,
                    OperatorCatalogService::new(Off),
                    kit.at_point(
                        "ryo_plan::expansion::concepts::state::service::prepare_rule_scope",
                    ),
                ),
            },
            expected: expected_lines(capture, "DIRECT-INPUT\t")?,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        expand_pack(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let steps = match (actual.rules.as_slice(), actual.unplanned.as_slice()) {
            ([_], []) => ryo_plan::expansion::service::calls(&actual.steps),
            _ => &[],
        };
        verify_scan("bound-scan", "DIRECT-INPUT", expected, steps, checks);
    }
}

/// Expand a single control query with the chosen production clock.
fn prepare_control(
    capture: &Capture,
    path: &str,
    prefix: &str,
    kit: ryo_replay::ComponentKit,
) -> Result<Preparation<PackInput<ryo_replay::ComponentKit>, Vec<String>>, ReplayError> {
    Ok(Preparation {
        prepared: PackInput {
            inputs: crate::suites::kind_check::control_inputs(capture, path)?,
            expander: ExpansionService::new(CatalogService, OperatorCatalogService::new(Off), kit),
        },
        expected: expected_lines(capture, prefix)?,
    })
}

/// Resolve an ordered projection with a source index other than zero.
pub(crate) struct OperatorCallsReplay;

impl ReplayCase<RecordingKit> for OperatorCallsReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.operator-call");
    type Prepared = PackInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = ryo_plan::expansion::types::ExpandedPack;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_control(
            capture,
            "controls/project.ryoql",
            "PROJECT\t",
            kit.at_point("ryo_plan::expansion::concepts::operators::service::build_operator_call"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        expand_pack(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        use ryo_operators::OperatorCall;
        let mut found = Vec::new();
        if let ([rule], []) = (actual.rules.as_slice(), actual.unplanned.as_slice())
            && let RuleEmit::Written(emit) = &rule.emit
            && let [
                OperatorCall::Base(_),
                OperatorCall::Select(_),
                OperatorCall::Project(project),
            ] = ryo_plan::expansion::service::calls(&actual.steps)
        {
            let columns = project
                .columns
                .iter()
                .map(AsRef::as_ref)
                .collect::<Vec<_>>()
                .join(",");
            found.push(format!(
                "PROJECT\tfrom={}\tcolumns={columns}\temit={}",
                usize::from(project.from),
                usize::from(emit.step)
            ));
        }
        matches_rows(checks, "ordered-projection", expected, &found);
    }
}

/// The repeated columns must resolve to the same call as the single final value.
pub(crate) struct CallArgumentsReplay;

impl ReplayCase<RecordingKit> for CallArgumentsReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.call-arguments");
    type Prepared = PackInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = ryo_plan::expansion::types::ExpandedPack;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_control(
            capture,
            "controls/repeated.ryoql",
            "PROJECT\t",
            kit.at_point("ryo_plan::expansion::concepts::arguments::service::deduplicate_args"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        expand_pack(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        OperatorCallsReplay::verify(expected, actual, checks);
    }
}

/// Verify the catalog base identity and its full ordered shape before projection.
pub(crate) struct RelationInputsReplay;

impl ReplayCase<RecordingKit> for RelationInputsReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.relation-input");
    type Prepared = PackInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = ryo_plan::expansion::types::ExpandedPack;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_control(
            capture,
            "controls/direct.ryoql",
            "CATALOG-INPUT\t",
            kit.at_point("ryo_plan::expansion::concepts::relations::service::resolve_relation"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        expand_pack(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        use ryo_operators::OperatorCall;
        let mut found = Vec::new();
        if let ([_], [], [relation]) = (
            actual.rules.as_slice(),
            actual.unplanned.as_slice(),
            actual.relations.as_slice(),
        ) && let RelationSource::Catalog(ryo_relations::Relation::SyntaxTree) = relation.source
            && let [OperatorCall::Base(input), OperatorCall::Select(_)] =
                ryo_plan::expansion::service::calls(&actual.steps)
        {
            let columns = ryo_table::table::service::columns(&relation.shape)
                .iter()
                .map(|column| format!("{}:{:?}", column.name.as_ref(), column.kind))
                .collect::<Vec<_>>()
                .join(",");
            found.push(format!(
                "CATALOG-INPUT\tindex={}\tname={}\tshape={columns}",
                u32::from(*input),
                relation.name.as_ref()
            ));
        }
        matches_rows(checks, "catalog-shape", expected, &found);
    }
}

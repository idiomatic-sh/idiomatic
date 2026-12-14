//! Replay for pack expansion step and relation counts.

use crate::builder::matches_rows;
use crate::builder::{relation_rows, verify_scan};
use crate::fixtures::{Environment, service};
use crate::suites::kind_check::{CorpusInputs, expected_lines, load_inputs};
use instrumentation::{Instruments, Off};
use ryo_operators::OperatorCatalogService;
use ryo_plan::{
    LowerService,
    lower::interface::Lower as _,
    lower::types::{LowerRequest, Plan, RelationSource, RuleEmit},
};
use ryo_relations::CatalogService;
use ryo_replay::RecordingKit;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;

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
pub(crate) struct PackInput<I: Instruments> {
    /// Public expansion service with the selected recorder.
    expander: <Environment<I> as ryo_plan::lower::service::LowerEnv>::Expand,
    /// Corpus declarations and compiled modules.
    inputs: CorpusInputs,
}

/// The archives describe the ordered declarations and each query's output.
#[derive(Eq, PartialEq)]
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

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for PackExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        crate::fixtures::change_heading(&mut self.headings)
    }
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
                expander: crate::fixtures::build_expansion(
                    CatalogService,
                    OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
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
                expander: crate::fixtures::build_expansion(
                    CatalogService,
                    OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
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
                expander: crate::fixtures::build_expansion(
                    CatalogService,
                    OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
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
            expander: crate::fixtures::build_expansion(
                CatalogService,
                OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
                kit,
            ),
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
        ) && let RelationSource::Catalog(ryo_relations::catalog::types::Relation::SyntaxTree) =
            relation.source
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

/// Lower join keys and scalar filters into a single row condition.
pub(crate) struct SelectConditionsReplay;

impl ReplayCase<RecordingKit> for SelectConditionsReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.select-condition");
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
            "DIRECT-INPUT\t",
            kit.at_point("ryo_plan::expansion::concepts::filters::service::lower_select_condition"),
        )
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
        verify_scan("written-filter", "DIRECT-INPUT", expected, steps, checks);
    }
}

/// Translate named join arguments into two-source select expressions.
pub(crate) struct JoinSelectsReplay;

impl ReplayCase<RecordingKit> for JoinSelectsReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.join-call");
    type Prepared = PackInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = ryo_plan::expansion::types::ExpandedPack;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_control(
            capture,
            "controls/join.ryoql",
            "JOIN-CALL\t",
            kit.at_point("ryo_plan::expansion::concepts::join::service::lower_join_select"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        expand_pack(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        use ryo_operators::compare::service::expression;
        use ryo_operators::operator_catalog::service::items;
        use ryo_operators::{
            Comparator, OperatorCall, PlanExpression, RowCondition, SelectedColumns, SourceAlias,
        };
        let mut found = Vec::new();
        if let ([_], []) = (actual.rules.as_slice(), actual.unplanned.as_slice())
            && let [
                OperatorCall::Base(_),
                OperatorCall::Base(_),
                OperatorCall::Select(join),
            ] = ryo_plan::expansion::service::calls(&actual.steps)
            && let [left, right] = join.sources.as_slice()
            && let (SourceAlias::Written(lhs), SourceAlias::Written(rhs)) =
                (&left.alias, &right.alias)
            && let RowCondition::Tested(condition) = &join.condition
            && let PlanExpression::Compare(key) = expression(condition)
            && key.comparator == Comparator::Equal
            && let (PlanExpression::Column(first), PlanExpression::Column(second)) =
                (key.left.as_ref(), key.right.as_ref())
            && first.alias == left.alias
            && second.alias == right.alias
            && let SelectedColumns::Items(outputs) = &join.columns
        {
            let projected = items(outputs)
                .iter()
                .map(|item| {
                    if let PlanExpression::Column(column) = &item.value
                        && let SourceAlias::Written(alias) = &column.alias
                    {
                        format!(
                            "{}={}.{}",
                            item.name.as_ref(),
                            alias.as_ref(),
                            column.column.as_ref()
                        )
                    } else {
                        String::from("unexpected column")
                    }
                })
                .collect::<Vec<_>>()
                .join(",");
            found.push(format!(
                "JOIN-CALL\tsources={},{}\tkey={}.{}={}.{}\toutputs={projected}",
                usize::from(left.step),
                usize::from(right.step),
                lhs.as_ref(),
                first.column.as_ref(),
                rhs.as_ref(),
                second.column.as_ref()
            ));
        }
        matches_rows(checks, "join-sides", expected, &found);
    }
}

/// Resolve span, text and tree transformations.
pub(crate) struct TextCallsReplay;

impl ReplayCase<RecordingKit> for TextCallsReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.text-call");
    type Prepared = PackInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = ryo_plan::expansion::types::ExpandedPack;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_control(
            capture,
            "controls/bounds.ryoql",
            "BOUNDS\t",
            kit.at_point(
                "ryo_plan::expansion::concepts::text_ops::service::build_text_and_tree_call",
            ),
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
        if let ([_], []) = (actual.rules.as_slice(), actual.unplanned.as_slice())
            && let [
                OperatorCall::Base(_),
                OperatorCall::Select(_),
                OperatorCall::SpanBounds(bounds),
            ] = ryo_plan::expansion::service::calls(&actual.steps)
        {
            found.push(format!(
                "BOUNDS\tfrom={}\tspan={}\tstart={}\tend={}",
                usize::from(bounds.from),
                bounds.span.as_ref(),
                bounds.start_output.as_ref(),
                bounds.end_output.as_ref()
            ));
        }
        matches_rows(checks, "span-outputs", expected, &found);
    }
}

/// Decode named and positional rows in the requested column order.
pub(crate) struct ConstantRowsReplay;

impl ReplayCase<RecordingKit> for ConstantRowsReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.constant-rows");
    type Prepared = PackInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = ryo_plan::expansion::types::ExpandedPack;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_control(
            capture,
            "controls/rows.ryoql",
            "CONSTANT-ROW\t",
            kit.at_point("ryo_plan::expansion::concepts::parsers::service::take_constant_rows"),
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
        if let ([_], []) = (actual.rules.as_slice(), actual.unplanned.as_slice())
            && let [OperatorCall::Rows(rows)] = ryo_plan::expansion::service::calls(&actual.steps)
        {
            let args = ryo_operators::operator_catalog::service::arguments(rows);
            let columns = args
                .columns
                .iter()
                .map(AsRef::as_ref)
                .collect::<Vec<_>>()
                .join(",");
            for row in &args.rows {
                let cells = row
                    .cells
                    .iter()
                    .map(AsRef::as_ref)
                    .collect::<Vec<_>>()
                    .join(",");
                found.push(format!("CONSTANT-ROW\tcolumns={columns}\tcells={cells}"));
            }
        }
        matches_rows(checks, "ordered-cells", expected, &found);
    }
}

/// Binding the input and parameter must reproduce the direct scan.
pub(crate) struct FragmentScopesReplay;

impl ReplayCase<RecordingKit> for FragmentScopesReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.fragment-scope");
    type Prepared = PackInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = ryo_plan::expansion::types::ExpandedPack;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        Ok(Preparation {
            prepared: PackInput {
                inputs: crate::suites::kind_check::fragment_inputs(capture)?,
                expander: crate::fixtures::build_expansion(
                    CatalogService,
                    OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
                    kit.at_point(
                        "ryo_plan::expansion::concepts::statements::service::build_fragment_scope",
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
        verify_scan("fragment-scan", "DIRECT-INPUT", expected, steps, checks);
    }
}

/// A batch of primitive, structured and builder requests with a shared recorder.
pub(crate) struct DecodingReplay;

impl ReplayCase<RecordingKit> for DecodingReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.decode-arguments");
    type Prepared = crate::fixtures::DecodingInput;
    type Expected = Vec<String>;
    type Output<'a> = Result<Vec<String>, ryo_plan::lower::types::PlanLoweringError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        use crate::fixtures::DecodingInput;
        use crate::suites::kind_check::{control_programs, text};
        use ryo_ryoql::parse::service::program;
        use ryo_ryoql::{Expression, RuleProgram};
        let programs = control_programs(capture, &["controls/repeated.ryoql"])?;
        let [RuleProgram::Parsed(root)] = programs.as_slice() else {
            return Err(ReplayError::new("missing parsed projection"));
        };
        let Some(Expression::Call(call)) = program(root).steps.last().map(|step| &step.expression)
        else {
            return Err(ReplayError::new("missing projection arguments"));
        };
        Ok(Preparation {
            prepared: DecodingInput::new(
                call.arguments.clone(),
                text(capture, "controls/parameter.txt")?.trim().to_owned(),
                kit,
            ),
            expected: expected_lines(capture, "DECODE\t")?,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        Ok(vec![
            state.primitives()?,
            state.values()?,
            state.graph()?,
            state.ordering()?,
            state.tables()?,
            state.builders()?,
        ])
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => matches_rows(checks, "decoded-arguments", expected, &rows),
            Err(error) => checks.check(
                "decoded-arguments",
                Err(ReplayError::new(format!("argument refusal: {error:?}"))),
            ),
        }
    }
}

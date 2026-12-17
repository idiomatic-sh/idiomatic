//! Replay for pack expansion step and relation counts.

use crate::builder;
use crate::fixtures::{Decoders, DecodingInput, PackInput};
use crate::suites::kind_check;
use crate::suites::kind_check::CorpusInputs;
use instrumentation::Instruments;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::ParameterName;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_plan::arguments::interface::ArgumentsServicePort;
use ryo_plan::captures::interface::CapturesServicePort;
use ryo_plan::deduplication::interface::DeduplicationServicePort;
use ryo_plan::expansion::interface::{ExpandRequest, ExpansionServicePort};
use ryo_plan::expansion::types::ExpandedPack;
use ryo_plan::expansion::types::RelationSource;
use ryo_plan::expansion::types::RuleEmit;
use ryo_plan::lower::errors::PlanLoweringError;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::types::LowerRequest;
use ryo_plan::lower::types::Plan;
use ryo_plan::operators::interface::OperatorsServicePort;
use ryo_plan::parsers::interface::ParsersServicePort;
use ryo_plan::text_ops::interface::TextOpsServicePort;
use ryo_relations::catalog::types::Relation;
use ryo_replay::{
    Capture, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_ryoql::parse::types::RuleProgram;
use ryo_ryoql::query_syntax::types::Expression;
use ryo_table::table::schema::Shape;
use std::marker::PhantomData;

/// Replay case verifying expanded rule steps and relation declarations through [`LowerServicePort`].
pub(crate) struct ExpansionReplay<I>(PhantomData<I>);

/// Prepared state for [`ExpansionReplay`].
pub(crate) struct ExpansionInput<L> {
    /// Lowering service bound to the active recording kit.
    service: L,
    /// Restored corpus pack inputs.
    inputs: CorpusInputs,
}

impl<I, L: LowerServicePort + 'static> ReplayCase<I, L> for ExpansionReplay<I>
where
    I: Instruments,
{
    const OPERATION: OperationId = OperationId::new("plan.expansion");
    type Prepared = ExpansionInput<L>;
    type Expected = Vec<String>;
    type Output<'a>
        = Plan
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: L,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = kind_check::load_inputs(capture)?;
        if capture.operation_count(<Self as ReplayCase<I, L>>::OPERATION)? != 1_u64 {
            return Err(ReplayError::new("expected one expansion load operation"));
        }
        let expected = kind_check::expected_lines(capture, "EXPANSION\t")?;
        Ok(Preparation {
            prepared: ExpansionInput {
                service: kit,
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
        builder::matches_rows(checks, "expansion-steps-and-relations", expected, &found);
    }
}

/// Expand the complete corpus pack before planner rewrites or partitioning.
pub(crate) struct ExpandPackReplay;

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

impl<Owner: ?Sized> Counterexample<Owner> for PackExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        crate::fixtures::change_heading(&mut self.headings)
    }
}

impl<X: ExpansionServicePort + 'static> ReplayCase<RecordingKit, X> for ExpandPackReplay {
    const OPERATION: OperationId = OperationId::new("plan.expand-pack");
    type Prepared = PackInput<X>;
    type Expected = PackExpected;
    type Output<'a> = ExpandedPack;

    fn prepare(
        capture: &Capture,
        kit: X,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = kind_check::load_inputs(capture)?;
        let headings = kind_check::expected_lines(capture, "JUDGE\t")?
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
                summary: kind_check::expected_lines(capture, "SUMMARY\t")?,
                relations: kind_check::expected_lines(capture, "RELATION\t")?,
                headings,
                rule_ids: inputs.rule_ids.clone(),
            },
            prepared: PackInput {
                expander: kit,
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
        builder::matches_rows(checks, "expanded-roots", &expected.summary, &summary);
        let relations = builder::relation_rows(&actual.relations);
        builder::matches_rows(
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
                let shape = &actual.steps[emit.step];
                let names = Shape::as_ref(shape)
                    .iter()
                    .map(|column| column.name.as_ref())
                    .collect::<Vec<_>>()
                    .join(",");
                format!("JUDGE\t{id}\theadings={names}")
            })
            .collect::<Vec<_>>();
        builder::matches_rows(
            checks,
            "expanded-emit-columns",
            &expected.headings,
            &headings,
        );
    }
}

/// Run the real expansion service with the recorder selected during preparation.
pub(super) fn expand_pack<X>(state: &PackInput<X>) -> ExpandedPack
where
    X: ExpansionServicePort,
{
    state.expander.expand(ExpandRequest {
        pack: &state.inputs.pack,
        hosted: &[],
        declared: &state.inputs.declared,
        bound_observations: &[],
    })
}

/// Resolve a non-leading subject and key for the direct syntax scan.
pub(crate) struct PackOutputsReplay;

impl<X: ExpansionServicePort + 'static> ReplayCase<RecordingKit, X> for PackOutputsReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.outputs");
    type Prepared = PackInput<X>;
    type Expected = Vec<String>;
    type Output<'a> = ExpandedPack;
    fn prepare(
        capture: &Capture,
        kit: X,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        Ok(Preparation {
            prepared: PackInput {
                inputs: kind_check::control_inputs(capture, "controls/direct.ryoql")?,
                expander: kit,
            },
            expected: kind_check::expected_lines(capture, "EMIT\t")?,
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
            && &actual.steps[rule.ordinal] == &rule.emit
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
        builder::matches_rows(checks, "resolved-output", expected, &found);
    }
}

/// Resolve a supplied parameter through the direct scan's predicate.
pub(crate) struct RuleScopesReplay;

impl<X: ExpansionServicePort + 'static> ReplayCase<RecordingKit, X> for RuleScopesReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.rule-scope");
    type Prepared = PackInput<X>;
    type Expected = Vec<String>;
    type Output<'a> = ExpandedPack;
    fn prepare(
        capture: &Capture,
        kit: X,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut inputs = kind_check::control_inputs(capture, "controls/parameter.ryoql")?;
        let [rule] = inputs.pack.rules.as_mut_slice() else {
            return Err(ReplayError::new("expected one parameterized root"));
        };
        let kind = kind_check::text(capture, "controls/parameter.txt")?.trim();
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
                expander: kit,
            },
            expected: kind_check::expected_lines(capture, "DIRECT-INPUT\t")?,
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
            ([_], []) => &actual.steps[..],
            _ => &[],
        };
        builder::verify_scan("bound-scan", "DIRECT-INPUT", expected, steps, checks);
    }
}

/// Expand a single control query with the chosen production clock.
pub(super) fn prepare_control<X>(
    capture: &Capture,
    path: &str,
    prefix: &str,
    kit: X,
) -> Result<Preparation<PackInput<X>, Vec<String>>, ReplayError> {
    Ok(Preparation {
        prepared: PackInput {
            inputs: kind_check::control_inputs(capture, path)?,
            expander: kit,
        },
        expected: kind_check::expected_lines(capture, prefix)?,
    })
}

/// Verify the catalog base identity and its full ordered shape before projection.
pub(crate) struct RelationInputsReplay;

impl<X: ExpansionServicePort + 'static> ReplayCase<RecordingKit, X> for RelationInputsReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.relation-input");
    type Prepared = PackInput<X>;
    type Expected = Vec<String>;
    type Output<'a> = ExpandedPack;
    fn prepare(
        capture: &Capture,
        kit: X,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_control(capture, "controls/direct.ryoql", "CATALOG-INPUT\t", kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        expand_pack(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut found = Vec::new();
        if let ([_], [], [relation]) = (
            actual.rules.as_slice(),
            actual.unplanned.as_slice(),
            actual.relations.as_slice(),
        ) && let RelationSource::Catalog(Relation::SyntaxTree) = relation.source
            && let [OperatorCall::Base(input), OperatorCall::Select(_)] = &actual.steps[..]
        {
            let columns = Shape::as_ref(&relation.shape)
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
        builder::matches_rows(checks, "catalog-shape", expected, &found);
    }
}

/// Lower join keys and scalar filters into a single row condition.
pub(crate) struct SelectConditionsReplay;

impl<X: ExpansionServicePort + 'static> ReplayCase<RecordingKit, X> for SelectConditionsReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.select-condition");
    type Prepared = PackInput<X>;
    type Expected = Vec<String>;
    type Output<'a> = ExpandedPack;
    fn prepare(
        capture: &Capture,
        kit: X,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_control(capture, "controls/direct.ryoql", "DIRECT-INPUT\t", kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        expand_pack(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let steps = match (actual.rules.as_slice(), actual.unplanned.as_slice()) {
            ([_], []) => &actual.steps[..],
            _ => &[],
        };
        builder::verify_scan("written-filter", "DIRECT-INPUT", expected, steps, checks);
    }
}

/// Translate named join arguments into two-source select expressions.
pub(crate) struct JoinSelectsReplay;

impl<X: ExpansionServicePort + 'static> ReplayCase<RecordingKit, X> for JoinSelectsReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.join-call");
    type Prepared = PackInput<X>;
    type Expected = Vec<String>;
    type Output<'a> = ExpandedPack;
    fn prepare(
        capture: &Capture,
        kit: X,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_control(capture, "controls/join.ryoql", "JOIN-CALL\t", kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        expand_pack(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut found = Vec::new();
        if let ([_], []) = (actual.rules.as_slice(), actual.unplanned.as_slice())
            && let [
                OperatorCall::Base(_),
                OperatorCall::Base(_),
                OperatorCall::Select(join),
            ] = &actual.steps[..]
            && let [left, right] = join.sources.as_slice()
            && let (SourceAlias::Written(lhs), SourceAlias::Written(rhs)) =
                (&left.alias, &right.alias)
            && let RowCondition::Tested(condition) = &join.condition
            && let PlanExpression::Compare(key) = condition.as_ref()
            && key.comparator == Comparator::Equal
            && let (PlanExpression::Column(first), PlanExpression::Column(second)) =
                (key.left.as_ref(), key.right.as_ref())
            && first.alias == left.alias
            && second.alias == right.alias
            && let SelectedColumns::Items(outputs) = &join.columns
        {
            let projected = outputs
                .as_ref()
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
        builder::matches_rows(checks, "join-sides", expected, &found);
    }
}

/// Binding the input and parameter must reproduce the direct scan.
pub(crate) struct FragmentScopesReplay;

impl<X: ExpansionServicePort + 'static> ReplayCase<RecordingKit, X> for FragmentScopesReplay {
    const OPERATION: OperationId = OperationId::new("plan.expansion.fragment-scope");
    type Prepared = PackInput<X>;
    type Expected = Vec<String>;
    type Output<'a> = ExpandedPack;
    fn prepare(
        capture: &Capture,
        kit: X,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        Ok(Preparation {
            prepared: PackInput {
                inputs: kind_check::fragment_inputs(capture)?,
                expander: kit,
            },
            expected: kind_check::expected_lines(capture, "DIRECT-INPUT\t")?,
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
            ([_], []) => &actual.steps[..],
            _ => &[],
        };
        builder::verify_scan("fragment-scan", "DIRECT-INPUT", expected, steps, checks);
    }
}

/// A batch of primitive, structured and builder requests with a shared recorder.
pub(crate) struct DecodingReplay;

impl<A, P, T, B> ReplayCase<RecordingKit, Decoders<A, P, T, B>> for DecodingReplay
where
    A: ArgumentsServicePort + DeduplicationServicePort + 'static,
    P: ParsersServicePort + CapturesServicePort + 'static,
    T: TextOpsServicePort + 'static,
    B: OperatorsServicePort + 'static,
{
    const OPERATION: OperationId = OperationId::new("plan.expansion.decode-arguments");
    type Prepared = DecodingInput<A, P, T, B>;
    type Expected = Vec<String>;
    type Output<'a> = Result<Vec<String>, PlanLoweringError>;

    fn prepare(
        capture: &Capture,
        kit: Decoders<A, P, T, B>,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let programs = kind_check::control_programs(capture, &["controls/repeated.ryoql"])?;
        let [RuleProgram::Parsed(root)] = programs.as_slice() else {
            return Err(ReplayError::new("missing parsed projection"));
        };
        let Some(Expression::Call(call)) = root.as_ref().steps.last().map(|step| &step.expression)
        else {
            return Err(ReplayError::new("missing projection arguments"));
        };
        Ok(Preparation {
            prepared: DecodingInput::new(
                call.arguments.clone(),
                kind_check::text(capture, "controls/parameter.txt")?
                    .trim()
                    .to_owned(),
                kit,
            ),
            expected: kind_check::expected_lines(capture, "DECODE\t")?,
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
            Ok(rows) => builder::matches_rows(checks, "decoded-arguments", expected, &rows),
            Err(error) => checks.check(
                "decoded-arguments",
                Err(ReplayError::new(format!("argument refusal: {error:?}"))),
            ),
        }
    }
}

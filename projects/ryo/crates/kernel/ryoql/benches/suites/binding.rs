//! Original binding phase observations reached through the public checker.
use super::check::{Input, restore};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;
/// Replay the authenticated bound fragment input spans expectation.
pub(crate) struct BindingReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for BindingReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.binding");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        use ryo_ryoql::ryo_ql_syntax::service::{modules, root_id, with_modules};
        let mut data = restore(capture, kit, "binding")?;
        let mutations = crate::fixtures::mutations(capture)?;
        let mut request = data
            .prepared
            .requests
            .first()
            .ok_or_else(|| ReplayError::new("missing primary captured root"))?
            .clone();
        let id = root_id(&request.text).to_string();
        let root = <&str>::from(ryo_ryoql::ryo_ql_syntax::service::root(&request.text));
        let changed = root.replacen(&mutations.binding_needle, "", 1);
        if changed == root {
            return Err(ReplayError::new("captured scalar binding changed"));
        }
        request.text = with_modules(
            id.as_str().into(),
            changed.as_str().into(),
            modules(&request.text),
        )
        .map_err(|error| ReplayError::new(error.to_string()))?;
        data.prepared.requests.push(request);
        Ok(data)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        super::check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut answers = actual;
        let last = answers
            .pop()
            .and_then(Result::err)
            .map(|error| format!("binding\trefusal\t{error}"))
            .into_iter()
            .collect::<Vec<_>>();
        let (refusal, positive): (Vec<_>, Vec<_>) = expected
            .iter()
            .cloned()
            .partition(|row| row.starts_with("binding\trefusal\t"));
        super::check::matches_rows(
            checks,
            "missing-required-scalar-and-call-origin",
            &refusal,
            &last,
        );
        super::check::compare(
            &positive,
            answers,
            checks,
            "bound-fragment-input-spans",
            |query, rows| {
                let id = &query.source;
                for contract in &query.linked.fragment_contracts {
                    for input in &contract.inputs {
                        rows.push(format!(
                            "binding\t{id}\t{}\t{}\t{}\t{}\t{}",
                            u64::from(contract.first),
                            u64::from(contract.result),
                            <&str>::from(ryo_ryoql::ryo_ql_syntax::service::written_name_text(
                                &input.name
                            )),
                            usize::from(input.span.start),
                            usize::from(input.span.end)
                        ));
                    }
                }
            },
        );
    }
}

/// Verify the contract input, remapped source and substituted filter literal together.
pub(crate) struct ArgumentsReplay;
impl ReplayCase<ryo_replay::RecordingKit> for ArgumentsReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.arguments");
    type Prepared = Input<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        super::check::invocation(
            capture,
            kit.at_point("ryo_ryoql::binding::service::bind_arguments"),
            "bound-call",
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        super::check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        use ryo_ryoql::ryo_ql_syntax::service::{
            written_literal_text, written_name_text, written_relation_text,
        };
        use ryo_ryoql::{ArgumentValue, Condition, Expression, SourceReference, WrittenOperand};
        super::check::compare(
            expected,
            actual,
            checks,
            "bound-input-and-scalar",
            |query, rows| {
                if let [contract] = query.linked.fragment_contracts.as_slice()
                    && let [input] = contract.inputs.as_slice()
                    && let ArgumentValue::Text(value) = &input.value
                    && let [step] = query.linked.steps.as_slice()
                    && let Expression::Select(select) = &step.expression
                    && let SourceReference::Relation(source) = &select.from.reference
                    && let [Condition::Test(filter)] = select.filters.as_slice()
                    && let WrittenOperand::Text(literal) = &filter.right
                {
                    rows.push(format!(
                        "bound-call\t{}\t{}\t{}\t{}\t{}",
                        <&str>::from(written_name_text(&input.name)),
                        <&str>::from(written_literal_text(value)),
                        step.name.0,
                        <&str>::from(written_relation_text(source)),
                        <&str>::from(written_literal_text(literal))
                    ));
                }
            },
        );
    }
}

//! Original query syntax phase observations reached through the public checker.
use super::check::{Input, restore};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;
/// Replay the authenticated root select and call expressions expectation.
pub(crate) struct QuerySyntaxReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for QuerySyntaxReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.query_syntax");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        restore(capture, kit, "query_syntax")
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        super::check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        super::check::compare(
            expected,
            actual,
            checks,
            "root-select-and-call-expressions",
            |query, rows| {
                let id = &query.source;
                for step in &query.root.steps {
                    match &step.expression {
                        ryo_ryoql::Expression::Select(select) => rows.push(format!(
                            "query_syntax\t{id}\t{}\tselect\t{}\t{}",
                            step.name.0,
                            matches!(select.join, ryo_ryoql::Joining::Joined(_)),
                            select.filters.len()
                        )),
                        ryo_ryoql::Expression::Call(call) => rows.push(format!(
                            "query_syntax\t{id}\t{}\tcall\t{}",
                            step.name.0,
                            <&str>::from(ryo_ryoql::ryo_ql_syntax::service::operation_name_text(
                                &call.name
                            ))
                        )),
                    }
                }
            },
        );
    }
}

/// Read exactly one call expression and compare all written arguments and offsets.
pub(crate) struct ExpressionReplay;
impl ReplayCase<ryo_replay::RecordingKit> for ExpressionReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.expression");
    type Prepared = super::ryo_ql_syntax::ReadInput<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = (
        &'a ryo_ryoql::QuerySourceId,
        Result<ryo_ryoql::WrittenProgram, ryo_ryoql::SyntaxError>,
    );
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        super::ryo_ql_syntax::written_call(
            capture,
            kit.at_point("ryo_ryoql::query_syntax::service::expression"),
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        super::ryo_ql_syntax::ReadReplay::<ryo_replay::ComponentKit>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        use ryo_ryoql::ryo_ql_syntax::service::{
            argument_name_text, operation_name_text, written_literal_text,
        };
        let mut rows = Vec::new();
        if let Ok(program) = actual.1
            && let [step] = program.steps.as_slice()
            && let ryo_ryoql::Expression::Call(call) = &step.expression
        {
            let mut fields = vec![
                String::from("written-call"),
                <&str>::from(operation_name_text(&call.name)).to_owned(),
            ];
            for arg in &call.arguments {
                fields.push(<&str>::from(argument_name_text(&arg.name)).to_owned());
                if let ryo_ryoql::ArgumentValue::Text(text) = &arg.value {
                    fields.push(<&str>::from(written_literal_text(text)).to_owned());
                } else {
                    fields.push(String::from("non-text argument"));
                }
            }
            fields.push(usize::from(call.span.start).to_string());
            fields.push(usize::from(call.span.end).to_string());
            rows.push(fields.join("\t"));
        }
        super::check::matches_rows(checks, "written-call-expression", expected, &rows);
    }
}

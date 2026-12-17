//! Original query syntax phase observations reached through the public checker.
use super::check;
use super::check::Input;
use super::ryo_ql_syntax::{ReadInput, ReadReplay};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_ryoql::program::types::WrittenProgram;
use ryo_ryoql::query_syntax::types::{ArgumentValue, Expression};
use ryo_ryoql::query_tokens::types::{QuerySourceId, QueryView};
use ryo_ryoql::ryo_ql_syntax::errors::SyntaxError;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;

/// Replay the authenticated root select and call expressions expectation.
pub(crate) struct QuerySyntaxReplay;
impl<K: Instruments, I: CheckServicePort + 'static> ReplayCase<K, I> for QuerySyntaxReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.query_syntax");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check::restore(capture, kit, "query_syntax")
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        check::compare(
            expected,
            actual,
            checks,
            "root-select-and-call-expressions",
            |query, rows| {
                let id = &query.source;
                for step in &query.root.steps {
                    match &step.expression {
                        Expression::Select(select) => rows.push(format!(
                            "query_syntax\t{id}\t{}\tselect\t{}\t{}",
                            step.name.0,
                            matches!(
                                select.join,
                                ryo_ryoql::query_syntax::types::Joining::Joined(_)
                            ),
                            select.filters.len()
                        )),
                        Expression::Call(call) => rows.push(format!(
                            "query_syntax\t{id}\t{}\tcall\t{}",
                            step.name.0,
                            <&str>::from(QueryView::from(call.name.as_ref()))
                        )),
                    }
                }
            },
        );
    }
}

/// Read exactly one call expression and compare all written arguments and offsets.
pub(crate) struct ExpressionReplay;
impl<K: Instruments, I: RyoQlSyntaxServicePort + 'static> ReplayCase<K, I> for ExpressionReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.expression");
    type Prepared = ReadInput<I>;
    type Expected = Vec<String>;
    type Output<'a> = (&'a QuerySourceId, Result<WrittenProgram, SyntaxError>);
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        super::ryo_ql_syntax::written_call(capture, kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <ReadReplay as ReplayCase<K, I>>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut rows = Vec::new();
        if let Ok(program) = actual.1
            && let [step] = program.steps.as_slice()
            && let Expression::Call(call) = &step.expression
        {
            let mut fields = vec![
                String::from("written-call"),
                <&str>::from(QueryView::from(call.name.as_ref())).to_owned(),
            ];
            for arg in &call.arguments {
                fields.push(<&str>::from(QueryView::from(arg.name.as_ref())).to_owned());
                if let ArgumentValue::Text(text) = &arg.value {
                    fields.push(<&str>::from(QueryView::from((text).as_ref())).to_owned());
                } else {
                    fields.push(String::from("non-text argument"));
                }
            }
            fields.push(usize::from(call.span.start).to_string());
            fields.push(usize::from(call.span.end).to_string());
            rows.push(fields.join("\t"));
        }
        check::matches_rows(checks, "written-call-expression", expected, &rows);
    }
}

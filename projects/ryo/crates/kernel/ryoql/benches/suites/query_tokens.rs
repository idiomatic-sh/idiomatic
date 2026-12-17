//! Original query tokens phase observations reached through the public checker.
use super::check;
use super::check::Input;
use super::query_syntax::ExpressionReplay;
use super::ryo_ql_syntax::{ReadInput, ReadReplay};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_ryoql::program::types::WrittenProgram;
use ryo_ryoql::query_syntax::types::Expression;
use ryo_ryoql::query_tokens::schema::QueryCursor;
use ryo_ryoql::query_tokens::types::GrammarFault;
use ryo_ryoql::query_tokens::types::{QuerySourceId, QueryView};
use ryo_ryoql::ryo_ql_syntax::errors::SyntaxError;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;
use ryo_ryoql::ryo_ql_syntax::schema::CatalogSources;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleCatalog;
use ryo_ryoql::{
    program_line::{
        interface::ProgramLineServicePort,
        types::{FragmentLine, ProgramLine},
    },
    query_syntax::{interface::QuerySyntaxServicePort, types::WrittenOperand},
    query_tokens::{
        interface::QueryTokensServicePort,
        types::{Keyword, Mark},
    },
};

/// Replay the authenticated written call argument labels expectation.
pub(crate) struct QueryTokensReplay;
impl<K: Instruments, I: CheckServicePort + 'static> ReplayCase<K, I> for QueryTokensReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.query_tokens");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check::restore(capture, kit, "query_tokens")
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
            "written-call-argument-labels",
            |query, rows| {
                let id = &query.source;
                for step in &query.root.steps {
                    if let Expression::Call(call) = &step.expression {
                        let operation = <&str>::from(QueryView::from(call.name.as_ref()));
                        for arg in &call.arguments {
                            rows.push(format!(
                                "query_tokens\t{id}\t{operation}\t{}",
                                <&str>::from(QueryView::from(arg.name.as_ref()))
                            ));
                        }
                    }
                }
            },
        );
    }
}

/// Measure the call parser and reuse the expression check for argument names, values, order and span.
pub(crate) struct CallReplay;
impl<
    K: Instruments,
    I: RyoQlSyntaxServicePort + 'static,
    F: FnOnce(&Capture) -> Result<(), ReplayError>,
> ReplayCase<K, (I, F)> for CallReplay
{
    const OPERATION: OperationId = OperationId::new("ryoql.call-tokens");
    type Prepared = ReadInput<I>;
    type Expected = Vec<String>;
    type Output<'a> = (&'a QuerySourceId, Result<WrittenProgram, SyntaxError>);
    fn prepare(
        capture: &Capture,
        (kit, verify): (I, F),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        verify(capture)?;
        super::ryo_ql_syntax::written_call(capture, kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <ReadReplay as ReplayCase<K, I>>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <ExpressionReplay as ReplayCase<K, I>>::verify(expected, actual, checks);
    }
}

/// Check independent token and expression boundaries before timing the integrated parser.
pub(crate) fn verify_grammar(
    capture: &Capture,
    tokens: impl for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
    expressions: impl for<'i> QuerySyntaxServicePort<QueryCursor<'i>, GrammarFault>,
    lines: impl for<'i> ProgramLineServicePort<QueryCursor<'i>, GrammarFault>,
) -> Result<(), ReplayError> {
    let request = crate::fixtures::invocation(capture)?;
    let source = <&str>::from(QueryView::from(&request.text));
    let catalog = <&QueryModuleCatalog>::from(&request.text);
    let mut import = QueryCursor::from(source.trim_start());
    let keyword = tokens.keyword(Keyword::Import)(&mut import);
    if !matches!(keyword,Ok(word) if word.0=="import") {
        return Err(ReplayError::new("missing import keyword"));
    }
    let alias = <&str>::from(import).trim_start();
    let word = tokens.word(&mut QueryCursor::from(alias)).map_err(fault)?;
    let name = tokens
        .name_or_string(&mut QueryCursor::from(alias))
        .map_err(fault)?;
    let number = tokens.number(&mut QueryCursor::from(alias));
    let mark = tokens.mark(Mark::Different)(&mut QueryCursor::from(alias));
    let function = tokens.function(&mut QueryCursor::from(alias));
    if word.0 != name.0 || number.is_ok() || mark.is_ok() || function.is_ok() {
        return Err(ReplayError::new("import alias token class changed"));
    }
    if i64::from(tokens.number(&mut QueryCursor::from("43")).map_err(fault)?) != 43
        || tokens.mark(Mark::Different)(&mut QueryCursor::from("!="))
            .map_err(fault)?
            .0
            != "!="
        || tokens
            .function(&mut QueryCursor::from("concat(a,b)"))
            .map_err(fault)?
            .arguments
            .len()
            != 2
    {
        return Err(ReplayError::new("valid token control changed"));
    }
    let quoted_source = source
        .find('"')
        .and_then(|offset| source.get(offset..))
        .ok_or_else(|| ReplayError::new("missing module name"))?;
    let quoted = tokens
        .quoted(&mut QueryCursor::from(quoted_source))
        .map_err(fault)?;
    let literal = tokens
        .string(&mut QueryCursor::from(quoted_source))
        .map_err(fault)?;
    let entry = CatalogSources::from(catalog)
        .find(|item| item.id.as_ref() == quoted.0)
        .ok_or_else(|| ReplayError::new("module not in capture"))?;
    if literal.as_ref() != quoted.0 {
        return Err(ReplayError::new("module literal differs from quoted token"));
    }
    let step = source
        .split_once(';')
        .ok_or_else(|| ReplayError::new("missing import terminator"))?
        .1
        .trim_start();
    let line = lines.line(&mut QueryCursor::from(step)).map_err(fault)?;
    let ProgramLine::Step(written) = line else {
        return Err(ReplayError::new("expected invocation step"));
    };
    let text = step
        .split_once('=')
        .ok_or_else(|| ReplayError::new("missing invocation assignment"))?
        .1
        .trim_start();
    let expression = expressions
        .expression(&mut QueryCursor::from(text))
        .map_err(fault)?;
    let call = tokens.call(&mut QueryCursor::from(text)).map_err(fault)?;
    if call.name.as_ref() != word.0
        || !matches!(&expression,Expression::Call(found) if found.name==call.name)
        || !matches!(&written.expression,Expression::Call(found) if found.name==call.name)
    {
        return Err(ReplayError::new("import and invocation differ"));
    }
    let body = <&str>::from(entry.text);
    let first = lines
        .fragment_line(&mut QueryCursor::from(body.trim_start()))
        .map_err(fault)?;
    if !matches!(first, FragmentLine::Input(_)) {
        return Err(ReplayError::new("missing relation input"));
    }
    let filter = body
        .split_once("where")
        .ok_or_else(|| ReplayError::new("missing captured comparison"))?
        .1
        .trim_start();
    let column = tokens
        .column_reference(&mut QueryCursor::from(filter))
        .map_err(fault)?;
    let operand = tokens
        .operand(&mut QueryCursor::from(filter))
        .map_err(fault)?;
    if !matches!(operand,WrittenOperand::Column(read) if read.column==column.column) {
        return Err(ReplayError::new("comparison column differs from operand"));
    }
    Ok(())
}
/// Preserve the failing grammar production's error mode.
fn fault(error: GrammarFault) -> ReplayError {
    ReplayError::new(format!("captured grammar input refused: {error:?}"))
}

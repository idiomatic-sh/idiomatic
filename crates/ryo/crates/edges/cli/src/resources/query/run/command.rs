//! `query run`: parses, checks, composes, calls the service, presents.

use crate::outcome::Outcome;
use ryo_query::RowLimit;
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase as _;

/// Default row limit sourced from `ryo_query::RowLimit::default()`.
fn default_limit() -> u64 {
    u64::try_from(usize::from(RowLimit::default())).unwrap_or(u64::MAX)
}

/// The arguments of `query run`.
#[derive(Clone, Debug, clap::Args)]
#[command(
    after_help = "Examples:\n  ryo query run --text 'let f = select * from \"function\"; emit f subject file key(span);'\n  ryo query run \\\n    --text 'let f = select * from \"function\"; emit f subject file key(span);' \\\n    --text 'let d = select * from \"package-dependency\"; emit d subject source key(source);'"
)]
pub(crate) struct RunArguments {
    /// The RyoQL text to run. Give it more than once to run several queries over one read of the repository: the answer then starts
    /// with a `rule` column, the query's place among them from 1, and has every query's columns.
    #[arg(long, required = true)]
    pub(super) text: Vec<String>,
    /// The most memory the run may hold, in bytes; zero means what the machine has. The repository's files must fit in it, and the
    /// run stops when the process holds more while it reads them.
    #[arg(long, default_value_t = 0_u64)]
    pub(super) memory_budget: u64,
    /// How many rows are shown; every row is counted.
    #[arg(long, default_value_t = default_limit())]
    pub(super) limit: u64,
}

/// Writes a finished `report` to `out` in the framing `render` picks (`Document::Whole` for JSON,
/// `Document::Lines` for text).
fn write_finished(
    report: &ryo_query::RunReport,
    render: &dyn crate::output::render::interface::Render,
    out: Box<dyn std::io::Write + Send>,
) -> Result<(), super::schemas::RunSchemaError> {
    let document = render.document();
    crate::output::written(
        render,
        out,
        |stream| super::schemas::write_report(report, stream, document),
        super::schemas::unwritten,
    )
}

/// Composes one worker pool and one `RowsUseCase` and runs `request` to a finished [`ryo_query::RunReport`].
///
/// # Errors
///
/// Returns [`super::schemas::RunSchemaError::Failed`] on composition or execution refusal.
fn execute_request<I>(
    request: ryo_query::RunRequest,
    memory_budget: u64,
    edge: &crate::edge::Edge,
    registered: &crate::languages::Registered,
    kit: I,
) -> Result<ryo_query::RunReport, super::schemas::RunSchemaError>
where
    I: instrumentation::Instruments,
{
    let pool = super::composition::pool(edge, kit.clone());
    let rows_use_case = super::composition::build(
        edge,
        registered,
        super::schemas::memory(memory_budget),
        pool,
        kit,
    )
    .map_err(super::schemas::RunSchemaError::Failed)?;
    rows_use_case
        .rows(request)
        .map_err(super::schemas::RunSchemaError::Failed)
}

/// Calls `rows_use_case` once with `request` and writes the finished `RunReport` to `out` in the
/// framing `render` picks (`Document::Whole` for JSON, `Document::Lines` for text).
///
/// # Errors
///
/// Returns `RunSchemaError::Failed` when `rows_use_case` refuses or fails, or
/// `RunSchemaError::OutputClosed` / `RunSchemaError::Output` when writing to `out` fails.
#[cfg(test)]
pub(super) fn answered_with(
    rows_use_case: &impl ryo_query::inbound::use_cases::rows::interface::RowsUseCase,
    request: ryo_query::RunRequest,
    render: &dyn crate::output::render::interface::Render,
    out: Box<dyn std::io::Write + Send>,
) -> Result<(), super::schemas::RunSchemaError> {
    let report = rows_use_case
        .rows(request)
        .map_err(super::schemas::RunSchemaError::Failed)?;
    write_finished(&report, render, out)
}

/// Composes one worker pool and one `RowsUseCase` and writes the answer to `out` through `edge`.
///
/// # Errors
///
/// Returns [`super::schemas::RunSchemaError`] on blank text, composition/execution refusal, or
/// output write failure.
#[cfg(test)]
pub(super) fn answered<I>(
    texts: &[String],
    limit: u64,
    memory_budget: u64,
    edge: &crate::edge::Edge,
    registered: &crate::languages::Registered,
    kit: I,
    out: Box<dyn std::io::Write + Send>,
) -> Result<(), super::schemas::RunSchemaError>
where
    I: instrumentation::Instruments,
{
    let request = super::schemas::request(edge.start.as_ref().to_owned(), texts, limit)?;
    let report = execute_request(request, memory_budget, edge, registered, kit)?;
    write_finished(&report, edge.render.as_ref(), out)
}

/// Runs `query run`: checks its arguments once through its schemas, composes and calls
/// `RowsUseCase::rows` first (while progress draws cleanly without an open pager), and only then
/// opens the render's output stream (settling progress and spawning any pager) to print the
/// finished `RunReport`.
pub(crate) fn run<I>(
    arguments: &RunArguments,
    edge: &crate::edge::Edge,
    registered: &crate::languages::Registered,
    kit: I,
) -> Outcome
where
    I: instrumentation::Instruments,
{
    let request = match super::schemas::request(
        edge.start.as_ref().to_owned(),
        &arguments.text,
        arguments.limit,
    ) {
        Ok(request) => request,
        Err(error) => return crate::output::fail(edge.render.as_ref(), &error, Outcome::Failure),
    };
    let report = match execute_request(request, arguments.memory_budget, edge, registered, kit) {
        Ok(report) => report,
        Err(error) => return crate::output::fail(edge.render.as_ref(), &error, Outcome::Error),
    };
    let mut ended = Ok(());
    let outcome = crate::output::stream(edge.render.as_ref(), Outcome::Success, |out| {
        ended = write_finished(&report, edge.render.as_ref(), out);
    });
    match super::schemas::delivered(ended) {
        Ok(()) => outcome,
        Err(error) => crate::output::fail(edge.render.as_ref(), &error, Outcome::Error),
    }
}

//! `query run`: parses, checks, composes, calls the service, presents.

use crate::outcome::Outcome;
use ryo_query::RowLimit;
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase;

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

/// Calls `rows_use_case` once with `request` and writes the finished `RunReport` to `out` in the
/// framing `render` picks (`Document::Whole` for JSON, `Document::Lines` for text).
///
/// # Errors
///
/// Returns `RunError::Failed` when `rows_use_case` refuses or fails, or
/// `RunError::OutputClosed` / `RunError::Output` when writing to `out` fails.
pub(super) fn answered_with(
    rows_use_case: &dyn RowsUseCase,
    request: ryo_query::RunRequest,
    render: &dyn crate::output::render::interface::Render,
    out: Box<dyn std::io::Write + Send>,
) -> Result<(), super::schemas::RunError> {
    let document = render.document();
    crate::output::written(
        render,
        out,
        |stream| {
            let report = rows_use_case
                .rows(request)
                .map_err(super::schemas::RunError::Failed)?;
            super::schemas::write_report(&report, stream, document)
        },
        super::schemas::unwritten,
    )
}

/// Composes one worker pool and one `RowsUseCase` and writes the answer to `out` through `edge`.
///
/// # Errors
///
/// Returns [`super::schemas::RunError`] on blank text, composition/execution refusal, or
/// output write failure.
pub(super) fn answered<I>(
    texts: &[String],
    limit: u64,
    memory_budget: u64,
    edge: &crate::edge::Edge,
    registered: &crate::languages::Registered,
    kit: I,
    out: Box<dyn std::io::Write + Send>,
) -> Result<(), super::schemas::RunError>
where
    I: instrumentation::Instruments,
{
    let request = super::schemas::request(edge.start.as_ref().to_owned(), texts, limit)?;
    let pool = super::composition::pool(edge, kit.clone());
    let rows_use_case = super::composition::build(
        edge,
        registered,
        super::schemas::memory(memory_budget),
        pool,
        kit,
    )
    .map_err(super::schemas::RunError::Failed)?;
    answered_with(rows_use_case.as_ref(), request, edge.render.as_ref(), out)
}

/// Runs `query run`: checks its arguments through its schemas before building the pool or service,
/// opens the render's output stream, composes and calls `RowsUseCase::rows` once inside the
/// callback, and prints the finished `RunReport`.
pub(crate) fn run<I>(
    arguments: &RunArguments,
    edge: &crate::edge::Edge,
    registered: &crate::languages::Registered,
    kit: I,
) -> Outcome
where
    I: instrumentation::Instruments,
{
    match super::schemas::request(
        edge.start.as_ref().to_owned(),
        &arguments.text,
        arguments.limit,
    ) {
        Err(error) => crate::output::fail(edge.render.as_ref(), &error, Outcome::Failure),
        Ok(_validated) => {
            let mut ended = Ok(());
            let outcome = crate::output::stream(edge.render.as_ref(), Outcome::Success, |out| {
                ended = answered(
                    &arguments.text,
                    arguments.limit,
                    arguments.memory_budget,
                    edge,
                    registered,
                    kit,
                    out,
                );
            });
            match super::schemas::delivered(ended) {
                Ok(()) => outcome,
                Err(error) => crate::output::fail(edge.render.as_ref(), &error, Outcome::Error),
            }
        }
    }
}

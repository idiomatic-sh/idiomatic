//! `query validate`: parses, checks, composes, calls the service, presents.

use crate::outcome::Outcome;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase as _;

/// The arguments of `query validate`.
#[derive(Clone, Debug, clap::Args)]
#[command(
    after_help = "Examples:\n  ryo query validate --text 'let f = select * from \"function\"; emit f subject file key(file);'"
)]
pub(crate) struct ValidateArguments {
    /// The RyoQL text to check.
    #[arg(long)]
    pub(super) text: String,
}

/// Checks the arguments, composes the validator with `languages` and `kit`, calls it once, and
/// shapes its answer; when it cannot answer, prints the error and returns the exit outcome.
pub(super) fn answer<I>(
    arguments: ValidateArguments,
    render: &dyn crate::output::render::interface::Render,
    languages: ryo_language::Languages,
    kit: I,
) -> Result<impl crate::output::render::interface::Encoded, Outcome>
where
    I: instrumentation::Instruments,
{
    let request = super::schemas::request(arguments.text)
        .map_err(|error| crate::output::fail(render, &error, Outcome::Failure))?;
    super::composition::build(languages, kit.clone())
        .validate(request)
        .map(|report| super::schemas::answer(report, kit))
        .map_err(|error| crate::output::fail(render, &error, Outcome::Error))
}

/// Runs `query validate`: checks its arguments through its schemas, composes its service, calls it
/// once, and prints the answer in the format `--format` chose.
pub(crate) fn run<I>(
    arguments: ValidateArguments,
    edge: &crate::edge::Edge,
    languages: ryo_language::Languages,
    kit: I,
) -> Outcome
where
    I: instrumentation::Instruments,
{
    match answer(arguments, edge.render.as_ref(), languages, kit) {
        Ok(verdict) => crate::output::present(edge.render.as_ref(), &verdict, Outcome::Success),
        Err(outcome) => outcome,
    }
}

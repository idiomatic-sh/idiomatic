//! Parsed input and the contract for running a checked query.
#[cfg(test)]
use super::schemas::RunSchemaError as RunRefusal;
use crate::outcome::Outcome;
use ryo_query::MemoryBudget;
#[cfg(test)]
use ryo_query::RunRequest;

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
    #[arg(long, default_value_t = super::schemas::default_limit())]
    pub(super) limit: u64,
}

/// A query with its row provider, report writer and destination already selected.
pub(crate) trait RunCommandServicePort {
    /// Check and deliver a query, opening the destination only after rows succeed.
    fn run(&self, input: RunInput) -> Outcome;

    /// Exercise the selected provider and encoder with a fallible test stream.
    #[cfg(test)]
    fn answer(
        &self,
        request: RunRequest,
        out: impl std::io::Write + Send,
    ) -> Result<(), RunRefusal>;
}

/// Invocation settings separated from the command's runtime input.
pub(crate) struct RunOptions {
    /// Queries and output limit.
    pub(crate) input: RunInput,
    /// Memory configuration for this invocation.
    pub(crate) memory: MemoryBudget,
}

/// Runtime values to validate before starting the workflow.
pub(crate) struct RunInput {
    /// Query texts supplied at the command line.
    pub(super) text: Vec<String>,
    /// Maximum number of rows to display.
    pub(super) limit: u64,
}

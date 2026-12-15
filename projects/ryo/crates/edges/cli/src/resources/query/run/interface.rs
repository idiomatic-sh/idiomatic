//! Parsed input and the contract for running a checked query.
use crate::outcome::Outcome;
use ryo_query::{MemoryBudget, RowsError, RunRequest};

/// The arguments of `query run`.
#[derive(Clone, Debug, clap::Args)]
#[command(
    after_help = "Examples:\n  ryo query run --text 'let f = select * from \"function\"; emit f subject file key(span);'\n  ryo query run \\\n    --text 'let f = select * from \"function\"; emit f subject file key(span);' \\\n    --text 'let d = select * from \"package-dependency\"; emit d subject source key(source);'"
)]
pub(crate) struct RunArguments {
    /// The RyoQL text to run. Give it more than once to run several queries over one read of the repository: the answer then starts
    /// with a `rule` column, the query's place among them from 1, and has every query's columns.
    #[arg(long, required = true)]
    pub(crate) text: Vec<String>,
    /// The most memory the run may hold, in bytes; zero means what the machine has. The repository's files must fit in it, and the
    /// run stops when the process holds more while it reads them.
    #[arg(long, default_value_t = 0_u64)]
    pub(crate) memory_budget: u64,
    /// How many rows are shown; every row is counted.
    #[arg(long, default_value_t = super::schemas::default_limit())]
    pub(crate) limit: u64,
}

/// A query with its row provider, report writer and destination already selected.
pub(crate) trait RunCommandServicePort {
    /// Deliver the checked request, opening the destination only after rows succeed.
    fn run(&self, request: RunRequest) -> Outcome;

    /// Exercise the selected provider and encoder with a fallible test stream.
    #[cfg(test)]
    fn answer(
        &self,
        request: RunRequest,
        out: impl std::io::Write + Send,
    ) -> Result<(), RunRefusal>;
}

/// A parsed invocation with its resolved repository root.
pub(crate) struct RunInput {
    /// Repository selected by the CLI.
    pub(crate) root: String,
    /// Arguments consumed by schema validation.
    pub(crate) arguments: RunArguments,
}

/// Run settings and request after validating all query texts.
pub(crate) struct CheckedRun {
    /// Workflow request with its checked queries and row limit.
    pub(crate) request: RunRequest,
    /// Memory configuration for this invocation.
    pub(crate) memory: MemoryBudget,
}

/// Why the arguments were refused, or the queries could not be answered.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum RunRefusal {
    /// A query text is empty.
    #[error("the query text is empty")]
    BlankText,
    /// The queries could not be answered: what is wrong, as `ryo_query` says it.
    #[error("{0}")]
    Failed(RowsError),
    /// Whoever reads the answer stopped reading, so it was not finished.
    #[error("whoever reads the answer stopped reading")]
    OutputClosed,
    /// The answer could not be written.
    #[error("output: {0}")]
    Output(String),
}

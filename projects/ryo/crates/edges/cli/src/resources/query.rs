//! `query`: one module per command.
use crate::edge::Edge;
use crate::output::render::types::InvocationOutcome;
use run::interface::RunArguments;
use validate::interface::ValidateArguments;

pub(crate) mod run;
pub(crate) mod validate;

/// Dispatches a parsed `query` subcommand for one invocation [`Edge`].
pub(crate) trait QueryDispatchServicePort {
    /// Executes `command` with the invocation context in `edge`.
    fn run(&self, edge: Edge, command: QueryCommand) -> InvocationOutcome;
}

/// The `query` commands.
#[derive(Debug, clap::Subcommand)]
pub(crate) enum QueryCommand {
    /// Run a RyoQL query over a repository and print the rows it gives.
    Run(RunArguments),
    /// Check a RyoQL query without running it, and say what is wrong with it.
    Validate(ValidateArguments),
}

//! `query`: one module per command.
use crate::outcome::Outcome;
use run::interface::RunArguments;
use validate::interface::ValidateArguments;

pub(crate) mod run;
pub(crate) mod validate;

/// The `query` commands.
#[derive(Debug, clap::Subcommand)]
pub(crate) enum QueryCommand {
    /// Run a RyoQL query over a repository and print the rows it gives.
    Run(RunArguments),
    /// Check a RyoQL query without running it, and say what is wrong with it.
    Validate(ValidateArguments),
}

/// Dispatch one parsed query to the command assembly selected at startup.
pub(crate) struct QueryDispatcher<'a, E, Dispatch> {
    /// This invocation's registered project, destination and instruments.
    edge: E,
    /// The command selected by the CLI root.
    dispatch: &'a Dispatch,
}

impl<'a, E, Dispatch: Fn(E, QueryCommand) -> Outcome> QueryDispatcher<'a, E, Dispatch> {
    /// Bind the selected command assembly to the current invocation.
    pub(crate) fn new(edge: E, dispatch: &'a Dispatch) -> Self {
        Self { edge, dispatch }
    }

    /// Run the requested command against this edge.
    pub(crate) fn run(self, command: QueryCommand) -> Outcome {
        (self.dispatch)(self.edge, command)
    }
}

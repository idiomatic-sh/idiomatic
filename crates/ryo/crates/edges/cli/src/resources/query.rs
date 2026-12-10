//! `query`: one module per command.

pub(crate) mod run;
pub(crate) mod validate;

/// The `query` commands.
#[derive(Debug, clap::Subcommand)]
pub(crate) enum QueryCommand {
    /// Run a RyoQL query over a repository and print the rows it gives.
    Run(run::command::RunArguments),
    /// Check a RyoQL query without running it, and say what is wrong with it.
    Validate(validate::command::ValidateArguments),
}

/// Dispatches `query` subcommands using the pre-built process edge.
pub(crate) struct QueryDispatcher<'a, I> {
    /// Edge holding root, skips, worker count, render, registered languages, and kit.
    edge: &'a crate::edge::Edge<I>,
}

impl<'a, I> QueryDispatcher<'a, I> {
    /// Creates a `query` dispatcher bound to `edge`.
    #[must_use = "invoke run() on QueryDispatcher"]
    pub(crate) fn new(edge: &'a crate::edge::Edge<I>) -> Self {
        Self { edge }
    }
}

impl<I: instrumentation::Instruments> QueryDispatcher<'_, I> {
    /// Runs one `query` command with the dispatcher's edge.
    pub(crate) fn run(&self, command: QueryCommand) -> crate::outcome::Outcome {
        match command {
            QueryCommand::Run(arguments) => {
                run::command::RunCommand::new(self.edge).run(&arguments)
            }
            QueryCommand::Validate(arguments) => {
                validate::composition::compose(self.edge).run(arguments)
            }
        }
    }
}

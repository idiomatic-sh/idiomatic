//! `query`: one module per command.

use crate::output::render::interface::Render;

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
pub(crate) struct QueryDispatcher<'a, I, R, Words, Trees> {
    /// Edge holding root, skips, worker count, render, registered languages, and kit.
    edge: &'a crate::edge::Edge<I, R, Words, Trees>,
}

impl<'a, I, R, Words, Trees> QueryDispatcher<'a, I, R, Words, Trees> {
    /// Creates a `query` dispatcher bound to `edge`.
    #[must_use = "invoke run() on QueryDispatcher"]
    pub(crate) fn new(edge: &'a crate::edge::Edge<I, R, Words, Trees>) -> Self {
        Self { edge }
    }
}

impl<
    I: instrumentation::Instruments,
    R: Render,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Trees: ryo_tree::trees::interface::TreesServicePort,
> QueryDispatcher<'_, I, R, Words, Trees>
{
    /// Runs one `query` command with the dispatcher's edge.
    pub(crate) fn run(&self, command: QueryCommand) -> crate::outcome::Outcome {
        match command {
            QueryCommand::Run(arguments) => {
                run::command::RunCommand::new(self.edge).run(&arguments)
            }
            QueryCommand::Validate(arguments) => {
                validate::composition::build(self.edge).run(arguments)
            }
        }
    }
}

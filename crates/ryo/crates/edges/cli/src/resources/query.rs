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

/// Runs one `query` command with the edge, registered languages, and injected kit.
pub(crate) fn run<I>(
    command: QueryCommand,
    edge: &crate::edge::Edge,
    registered: &crate::languages::Registered,
    kit: I,
) -> crate::outcome::Outcome
where
    I: instrumentation::Instruments,
{
    match command {
        QueryCommand::Run(arguments) => run::command::run(&arguments, edge, registered, kit),
        QueryCommand::Validate(arguments) => {
            validate::command::run(arguments, edge, registered.languages(), kit)
        }
    }
}

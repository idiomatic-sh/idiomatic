//! Private implementation of the CLI runner over console and captured output destinations.
use super::query::QueryDispatchServicePort;
use super::{Cli, CliRunnerServicePort, CommandLine, Resource};
use crate::edge::{CommandPoint, Edge};
use crate::outcome::Outcome;
use crate::output::render::types::{InvocationOutcome, OutputMode};
use clap::FromArgMatches;
use instrumentation::Instruments;
use ryo_language::author::types::RootPath;
use std::panic::AssertUnwindSafe;
use std::process::ExitCode;

/// Runs parsed command lines through console or captured output with one startup configuration.
pub(super) struct CliRunnerService<I, D> {
    /// Recorder for this runner and its selected commands.
    kit: I,
    /// Process directory read once at startup.
    start: RootPath,
    /// Pre-wired query command dispatcher supplied by the CLI composition root.
    dispatch: D,
}

impl<I: Instruments, D> CliRunnerService<I, D> {
    /// Bind the startup environment and query dispatcher once for this runner.
    pub(super) const fn new(kit: I, start: RootPath, dispatch: D) -> Self {
        Self {
            kit,
            start,
            dispatch,
        }
    }
}

impl<I, D> CliRunnerServicePort for CliRunnerService<I, D>
where
    I: Instruments,
    D: QueryDispatchServicePort,
{
    fn run(&self, arguments: CommandLine) -> ExitCode {
        self.dispatch(arguments, OutputMode::Console).0
    }

    fn run_captured(&self, arguments: CommandLine) -> (ExitCode, Vec<u8>) {
        self.dispatch(arguments, OutputMode::Capture)
    }
}

impl<I, D> CliRunnerService<I, D>
where
    I: Instruments,
    D: QueryDispatchServicePort,
{
    /// Use the same parsing, composition and panic boundary for both output modes.
    fn dispatch(&self, arguments: CommandLine, mode: OutputMode) -> (ExitCode, Vec<u8>) {
        super::report_panics();
        let start = &self.start;
        let dispatch = &self.dispatch;
        // Convert command panics to outcomes before returning to the recorder, so
        // it can close this attempt even when a provider fails during connection.
        let invocation =
            self.kit.measure(
                CommandPoint::Dispatch.into(),
                || match std::panic::catch_unwind(AssertUnwindSafe(move || {
                    super::color(&arguments.0);
                    let matches = match super::command().try_get_matches_from(arguments.0) {
                        Ok(matches) => matches,
                        Err(error) => return super::usage(&error, mode),
                    };
                    let cli = match <Cli as FromArgMatches>::from_arg_matches(&matches) {
                        Ok(cli) => cli,
                        Err(error) => return super::usage(&error, mode),
                    };
                    let edge = Edge {
                        start: cli.root.map_or_else(|| start.clone(), RootPath::from),
                        format: cli.output.format(),
                        mode,
                    };
                    match cli.resource {
                        Resource::Query(subcommand) => {
                            QueryDispatchServicePort::run(dispatch, edge, subcommand)
                        }
                    }
                })) {
                    Ok(invocation) => invocation,
                    Err(_) => InvocationOutcome::uncaptured(Outcome::Error),
                },
            );
        (
            ExitCode::from(invocation.outcome),
            invocation.captured.into_vec(),
        )
    }
}

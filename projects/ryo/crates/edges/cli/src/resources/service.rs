//! Command dispatch shared by console and captured runs.

use super::{
    Cli, CliRunnerServicePort, CommandLine, Resource, color, command, report_panics, usage,
};
use crate::languages::Registered;
use crate::output::PresentationServicePort as _;
use crate::output::progress::ProgressSlot;
use crate::output::render::interface::Render;
use crate::output::render::types::{Destination, Format};
use instrumentation::Instruments;
use ryo_language::{Dictionaries, FixedNamesError, RootPath};
use ryo_query::WorkerCount;
use ryo_tree::trees::interface::TreesServicePort;

/// Startup state shared by commands. Each dispatch creates its own destination and progress slot.
pub(super) struct CliRunnerService<I, Connect, Present, Dispatch> {
    /// Recorder for this runner and its selected commands.
    kit: I,
    /// Default project directory, overridden by the command's root option.
    start: RootPath,
    /// Number of workers available when the process started.
    machine: WorkerCount,
    /// Establish linked project inputs after parsing succeeds.
    connect: Connect,
    /// Choose the renderer from this command's global options.
    present: Present,
    /// Route the parsed command through the operation selected by the root.
    dispatch_query: Dispatch,
}

impl<I, Connect, Present, Dispatch> CliRunnerService<I, Connect, Present, Dispatch>
where
    I: Instruments,
{
    /// Store both selections without connecting a project or opening output.
    pub(super) const fn new(
        kit: I,
        start: RootPath,
        machine: WorkerCount,
        connect: Connect,
        present: Present,
        dispatch_query: Dispatch,
    ) -> Self {
        Self {
            kit,
            start,
            machine,
            connect,
            present,
            dispatch_query,
        }
    }
}

impl<I, Connect, Present, Dispatch, Words, Trees, R> CliRunnerServicePort
    for CliRunnerService<I, Connect, Present, Dispatch>
where
    I: Instruments,
    Connect: Fn() -> Result<Registered<I, Words, Trees>, FixedNamesError>,
    Words: Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    Present: Fn(Format, ProgressSlot, Destination, I) -> R,
    R: Render,
    Dispatch: Fn(
        crate::edge::Edge<I, R, Words, Trees>,
        super::query::QueryCommand,
    ) -> crate::outcome::Outcome,
{
    fn run(&self, arguments: CommandLine) -> std::process::ExitCode {
        self.dispatch(arguments, Destination::Console)
    }

    fn run_captured(&self, arguments: CommandLine) -> (std::process::ExitCode, Vec<u8>) {
        let output = crate::output::render::types::Held::default();
        let status = self.dispatch(arguments, Destination::Captured(output.clone()));
        (status, output.take())
    }
}

impl<I, Connect, Present, Dispatch, Words, Trees, R> CliRunnerService<I, Connect, Present, Dispatch>
where
    I: Instruments,
    Connect: Fn() -> Result<Registered<I, Words, Trees>, FixedNamesError>,
    Words: Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    Present: Fn(Format, ProgressSlot, Destination, I) -> R,
    R: Render,
    Dispatch: Fn(
        crate::edge::Edge<I, R, Words, Trees>,
        super::query::QueryCommand,
    ) -> crate::outcome::Outcome,
{
    /// Use the same parsing, composition and panic boundary for both destinations.
    fn dispatch(&self, arguments: CommandLine, destination: Destination) -> std::process::ExitCode {
        report_panics();
        let slot = ProgressSlot::default();
        let run_slot = slot.clone();
        let start = &self.start;
        let machine = self.machine;
        let connect = &self.connect;
        let present = &self.present;
        let dispatch_query = &self.dispatch_query;
        let render_kit = &self.kit;
        // Convert command panics to outcomes before returning to the recorder, so
        // it can close this attempt even when a provider fails during connection.
        let outcome = self
            .kit
            .measure(crate::edge::CommandPoint::Dispatch.into(), || {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                    color(&arguments.0);
                    let matches = match command().try_get_matches_from(arguments.0) {
                        Ok(matches) => matches,
                        Err(error) => return usage(&error),
                    };
                    let cli = match <Cli as clap::FromArgMatches>::from_arg_matches(&matches) {
                        Ok(cli) => cli,
                        Err(error) => return usage(&error),
                    };
                    let render = present(
                        cli.output.format(),
                        run_slot,
                        destination,
                        render_kit.clone(),
                    );
                    let shown = render.progress_shown();
                    crate::output::progress::with_progress(shown, || {
                        let registered = match connect() {
                            Ok(set) => set,
                            Err(error) => {
                                return render.fail(&error, crate::outcome::Outcome::Error);
                            }
                        };
                        let start = cli.root.map_or_else(|| start.clone(), RootPath::from);
                        let edge = crate::edge::Edge::new(start, machine, registered, render);
                        match cli.resource {
                            Resource::Query(subcommand) => {
                                super::query::QueryDispatcher::new(edge, dispatch_query)
                                    .run(subcommand)
                            }
                        }
                    })
                }))
                .unwrap_or(crate::outcome::Outcome::Error)
            });
        slot.settle();
        std::process::ExitCode::from(outcome)
    }
}

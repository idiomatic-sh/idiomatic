//! The edge every command takes: what the command line read of where it runs, built once before the command runs and
//! handed to it, so no command reads the process's directory, its worker count, or its own format switches.
use crate::output::render::types::{Format, OutputMode};
use instrumentation::PointName;
use ryo_language::author::types::{FilePath, RootPath};
use ryo_language::connection::concepts::languages::types::Languages;
use ryo_query::inbound::use_cases::query::types::QueryWorkers;
use std::fmt::{Debug, Formatter, Result as FmtResult};

/// Pure invocation context read once from the command line and handed to the selected resource.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Edge {
    /// The project's directory: where the command reads, with no search in its ancestors.
    pub(crate) start: RootPath,
    /// Output format selected from `--format`, `--json`, or `--quiet`.
    pub(crate) format: Format,
    /// Whether stdout targets the console or an in-memory capture buffer.
    pub(crate) mode: OutputMode,
}

/// Wired project context bound by the CLI root after connecting the linked language providers.
pub(crate) struct WiredEdge<I, R, Words, Trees, W, P> {
    /// Inputs for constructing the selected project workflow.
    pub(crate) project: QueryProject<I, Words, Trees, W, P>,
    /// The render the command line's format picked, holding the run's progress slot.
    pub(crate) render: R,
    /// Injected instrumentation kit for the run.
    pub(crate) kit: I,
}

/// Project inputs retained until a valid query needs a worker.
pub(crate) struct QueryProject<I, Words, Trees, W, P> {
    /// The project's directory: where the command reads, with no search in its ancestors.
    pub(crate) start: RootPath,
    /// The directories every walk of the project skips: those the linked languages never read.
    pub(crate) skipped: Vec<FilePath>,
    /// How many threads the machine can run at once, read once where the process starts.
    pub(crate) machine: QueryWorkers,
    /// Ordered connections shared by validation, scan and cross-file execution.
    pub(crate) languages: Languages<W, P>,
    /// Dictionary factory selected for every walk and worker.
    pub(crate) dictionaries: Words,
    /// Factory for the worker trees.
    pub(crate) trees: Trees,
    /// Instruments shared with the workers.
    pub(crate) kit: I,
}

impl<I, R, Words, Trees, W, P> Debug for WiredEdge<I, R, Words, Trees, W, P> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(WiredEdge))
            .field("start", &self.project.start)
            .field("skipped", &self.project.skipped)
            .field("machine", &self.project.machine)
            .finish_non_exhaustive()
    }
}

/// The CLI runner and command boundaries.
#[derive(Clone, Copy, Debug)]
pub(crate) enum CommandPoint {
    /// Parse the arguments, connect the project, dispatch and render the answer.
    Dispatch,
    /// Execute a query and deliver its rows.
    Run,
    /// Validate and present a query.
    Validate,
}

impl From<CommandPoint> for PointName {
    fn from(point: CommandPoint) -> Self {
        match point {
            CommandPoint::Dispatch => const { instrumentation::point_literal(b"cli.runner") },
            CommandPoint::Run => const { instrumentation::point_literal(b"cli.query.run") },
            CommandPoint::Validate => {
                const { instrumentation::point_literal(b"cli.query.validate") }
            }
        }
    }
}

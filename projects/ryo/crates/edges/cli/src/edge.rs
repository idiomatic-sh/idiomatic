//! The edge every command takes: what the command line read of where it runs, built once before the command runs and
//! handed to it, so no command reads the process's directory, its worker count, or its own format switches.
use crate::languages::Registered;
use crate::output::render::interface::Render;
use instrumentation::{Instruments, PointName};
use ryo_language::{Dictionaries, FilePath, RootPath};
use ryo_query::{SkippedDirectories, WorkerCount};
use ryo_tree::trees::interface::TreesServicePort;
use std::fmt::{Debug, Formatter, Result as FmtResult};

/// What every command reads of where it runs: the directory the command line names as its root,
/// the directories a walk skips, the selected render adapter, the machine's worker count,
/// the registered language connections, and the injected instrumentation kit.
pub(crate) struct Edge<I, R, Words, Trees> {
    /// Inputs for constructing the selected project workflow.
    pub(crate) project: QueryProject<I, Words, Trees>,
    /// The render the command line's format picked, holding the run's progress slot.
    pub(crate) render: R,
    /// Injected instrumentation kit for the run.
    pub(crate) kit: I,
}

/// Project inputs retained until a valid query needs a worker.
pub(crate) struct QueryProject<I, Words, Trees> {
    /// The project's directory: where the command reads, with no search in its ancestors.
    pub(crate) start: RootPath,
    /// The directories every walk of the project skips: those the linked languages never read.
    pub(crate) skipped: SkippedDirectories,
    /// How many threads the machine can run at once, read once where the process starts.
    pub(crate) machine: WorkerCount,
    /// Paired language connections registered once at startup.
    pub(crate) registered: Registered<I, Words, Trees>,
}

impl<I: Instruments, R: Render, Words: Dictionaries<Instruments = I>, Trees: TreesServicePort>
    Edge<I, R, Words, Trees>
{
    /// Builds the command edge using the registered language set's declared skips.
    #[must_use = "pass Edge to the dispatched resource command"]
    pub(crate) fn new(
        start: RootPath,
        machine: WorkerCount,
        registered: Registered<I, Words, Trees>,
        render: R,
    ) -> Self {
        let skipped: Vec<FilePath> = registered
            .skipped()
            .into_iter()
            .map(|key| FilePath::from(String::from(key)))
            .collect();
        Self {
            render,
            kit: registered.kit.clone(),
            project: QueryProject {
                start,
                skipped: SkippedDirectories(skipped),
                machine,
                registered,
            },
        }
    }
}

impl<I, R, Words, Trees> Debug for Edge<I, R, Words, Trees> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(Edge))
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

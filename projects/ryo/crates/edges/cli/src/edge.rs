//! The edge every command takes: what the command line read of where it runs, built once before the command runs and
//! handed to it, so no command reads the process's directory, its worker count, or its own format switches.

use crate::languages::Registered;
use crate::output::render::interface::Render;
use ryo_language::{FilePath, RootPath};
use ryo_query::{SkippedDirectories, WorkerCount};
use std::fmt;

/// What every command reads of where it runs: the directory the command line names as its root,
/// the directories a walk skips, the selected render adapter, the machine's worker count,
/// the registered language connections, and the injected instrumentation kit.
pub(crate) struct Edge<I> {
    /// The project's directory: where the command reads, with no search in its ancestors.
    pub(crate) start: RootPath,
    /// The directories every walk of the project skips: those the linked languages never read.
    pub(crate) skipped: SkippedDirectories,
    /// The render the command line's format picked, holding the run's progress slot.
    // ignore: idiomatic.arch/no-dyn-trait - CLI Edge carries runtime-selected output Render adapter
    pub(crate) render: Box<dyn Render>,
    /// How many threads the machine can run at once, read once where the process starts.
    pub(crate) machine: WorkerCount,
    /// Paired language connections registered once at startup.
    pub(crate) registered: Registered<I>,
    /// Injected instrumentation kit for the run.
    pub(crate) kit: I,
}

impl<I: instrumentation::Instruments> Edge<I> {
    /// Builds the command edge using the registered language set's declared skips.
    #[must_use = "pass Edge to the dispatched resource command"]
    pub(crate) fn new(
        start: RootPath,
        machine: WorkerCount,
        registered: Registered<I>,
        // ignore: idiomatic.arch/no-dyn-trait - CLI Edge carries runtime-selected output Render adapter
        render: Box<dyn Render>,
        kit: I,
    ) -> Self {
        let skipped: Vec<FilePath> = registered
            .languages()
            .skipped()
            .into_keys()
            .map(|key| FilePath::from(String::from(<&'static str>::from(key))))
            .collect();
        Self {
            start,
            skipped: SkippedDirectories(skipped),
            render,
            machine,
            registered,
            kit,
        }
    }
}

impl<I> fmt::Debug for Edge<I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(Edge))
            .field("start", &self.start)
            .field("skipped", &self.skipped)
            .field("machine", &self.machine)
            .finish_non_exhaustive()
    }
}

/// The command boundary selected after parsing.
#[derive(Clone, Copy, Debug)]
pub(crate) enum CommandPoint {
    /// Execute a query and deliver its rows.
    Run,
    /// Validate and present a query.
    Validate,
}

impl From<CommandPoint> for instrumentation::PointName {
    fn from(point: CommandPoint) -> Self {
        match point {
            CommandPoint::Run => const { instrumentation::point_literal(b"cli.query.run") },
            CommandPoint::Validate => {
                const { instrumentation::point_literal(b"cli.query.validate") }
            }
        }
    }
}

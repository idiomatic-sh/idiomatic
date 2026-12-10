//! The edge every command takes: what the command line read of where it runs, built once before the command runs and
//! handed to it, so no command reads the process's directory, its worker count, or its own format switches.

use crate::output::render::interface::Render;
use ryo_language::RootPath;
use ryo_query::{SkippedDirectories, WorkerCount};
use std::fmt;

/// What every command reads of where it runs: the directory the command line names as its root,
/// the directories a walk skips, the selected render adapter, and the machine's worker count.
pub(crate) struct Edge {
    /// The project's directory: where the command reads, with no search in its ancestors.
    pub(crate) start: RootPath,
    /// The directories every walk of the project skips: those the linked languages never read.
    pub(crate) skipped: SkippedDirectories,
    /// The render the command line's format picked, holding the run's progress slot.
    pub(crate) render: Box<dyn Render>,
    /// How many threads the machine can run at once, read once where the process starts.
    pub(crate) machine: WorkerCount,
}

impl fmt::Debug for Edge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(Edge))
            .field("start", &self.start)
            .field("skipped", &self.skipped)
            .field("machine", &self.machine)
            .finish_non_exhaustive()
    }
}

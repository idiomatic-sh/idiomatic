//! The types of the `tools` port: plain data, public fields and derives, with no constructor and no inherent impl.

use asymptote_values::domain::manifest::types::{Argv, Isolation, Jobs, ProductRoot, Seconds};

/// Which repository the command may discover through Git's environment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecutionTree {
    /// Run in the user's normal working tree and environment.
    Working,
    /// Run in a private checkout with its own Git metadata.
    Staged,
}

/// One run asked of a tool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invocation {
    /// Repository context for child processes.
    pub tree: ExecutionTree,
    /// The command line.
    pub argv: Argv,
    /// Where it runs: the product's root, so a tool's own configuration resolves the same whatever is checked.
    pub directory: ProductRoot,
    /// How long it may run.
    pub timeout: Seconds,
}

/// A process's exit code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ExitCode(pub i32);

/// Why a tool could not start, said for the user.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StartProblem(pub Box<str>);

/// How a run ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending {
    /// It exited with this code.
    Exited(ExitCode),
    /// A signal ended it, which is never how a linter finishes.
    Signalled,
    /// It ran past its timeout, and everything it started was killed.
    TimedOut,
    /// It could not start.
    Unstartable(StartProblem),
}

/// What a run wrote to one stream, as text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Captured(pub Box<str>);

/// A finished run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completion {
    /// How it ended.
    pub ending: Ending,
    /// What it wrote to stdout.
    pub stdout: Captured,
    /// What it wrote to stderr.
    pub stderr: Captured,
}

/// Completed runs returned by a [`Batch`], in exact `batch.invocations` order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completions(pub Vec<Completion>);

/// The process group a running tool leads: its leader's process id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroupId(pub u32);

/// One scheduled tool invocation paired with its concurrency isolation rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScheduledInvocation {
    /// The tool id being executed, used for progress reporting.
    pub tool: asymptote_values::domain::violations::types::ToolId,
    /// The invocation to run.
    pub invocation: Invocation,
    /// How this run may overlap with sibling runs in the same batch.
    pub isolation: Isolation,
}

/// A batch of invocations executed with bounded concurrency.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    /// Invocations to execute, in manifest order.
    pub invocations: Vec<ScheduledInvocation>,
    /// Maximum number of invocations that may execute simultaneously.
    pub jobs: Jobs,
}

/// Zero-based position of an invocation within its [`Batch`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotIndex(pub usize);

/// Count of invocations currently executing in a batch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActiveRuns(pub usize);

/// Whether an exclusive invocation currently owns the batch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExclusiveRun {
    /// No exclusive invocation is executing.
    #[default]
    Idle,
    /// One exclusive invocation is executing alone.
    Active,
}

/// Whether a pending invocation may start now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotAvailability {
    /// Compatible with all currently running invocations.
    Ready,
    /// Must wait until conflicting work completes.
    Blocked,
}

/// Completion state of one slot in a [`Batch`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SlotOutcome {
    /// Not yet completed.
    #[default]
    Pending,
    /// Completed with this result.
    Completed(Completion),
}

/// Shared scheduler state for bounded concurrent batch execution.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BatchSchedule {
    /// Pending invocation indices in manifest order.
    pub pending: std::collections::VecDeque<SlotIndex>,
    /// Number of invocations currently executing.
    pub active: ActiveRuns,
    /// Whether an exclusive invocation currently holds the worker pool.
    pub exclusive: ExclusiveRun,
    /// Resource lock names held by currently executing invocations.
    pub locks: std::collections::BTreeSet<asymptote_values::domain::manifest::types::LockName>,
    /// Completed results indexed by manifest position.
    pub results: Vec<SlotOutcome>,
}

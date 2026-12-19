//! The types of the `manifest` concept: plain data, public fields and derives, with no constructor and no inherent
//! impl.

use std::collections::BTreeMap;

use crate::domain::operations::types::MeasureName;
use crate::domain::violations::types::ToolId;

/// The product's root: the directory holding its `asymptote.toml`, absolute. Every path asymptote keys is relative
/// to it, and every tool runs in it.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProductRoot(pub Box<str>);

/// One argument of a command line.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Argument(pub Box<str>);

/// A command line: the program, then its arguments.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Argv(pub Vec<Argument>);

/// The command that fixes what a tool reports, when it has one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fix {
    /// This command.
    Command(Argv),
    /// None.
    Absent,
}

/// What a tool's run is read as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    /// A SARIF 2.1.0 log on stdout: the run completed when it parses, and an exit of 2 or more is a failure.
    Sarif,
    /// Its exit status alone: 0 passes, anything else fails.
    ExitStatus,
    /// Bencher Metric Format on stdout: the run completed when it exits 0 and its stdout parses.
    Bmf,
    /// A `JUnit` report on stdout: passes when it exits 0 with no failed or errored test case; fails otherwise without lockfile records.
    Junit,
}

/// A label a tool carries, which `check --groups` selects by: asymptote gives no group a meaning.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Group(pub Box<str>);

/// Whether a check runs a tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Running {
    /// At least one of its groups is selected.
    Runs,
    /// None of its groups are selected.
    Skips,
}

/// Which groups a check runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Groups {
    /// Every tool.
    All,
    /// Only the tools of these groups.
    Only(Vec<Group>),
}

/// A number of seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Seconds(pub u64);

/// How many whole percent from its best a measure may move before a run fails.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Percent(pub u32);

/// Whether lower or higher values of a Bencher Metric Format measure are better.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Direction {
    /// Lower values are better: the default.
    #[default]
    LowerIsBetter,
    /// Higher values are better.
    HigherIsBetter,
}

/// A git pathspec, relative to the product's root, naming files a tool reads.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pathspec(pub Box<str>);

/// How many tools a check may run at the same time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Jobs(pub u32);

/// How a manifest configures concurrent tool execution.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum JobLimit {
    /// One tool at a time: the default when `jobs` is omitted.
    #[default]
    Serial,
    /// Up to this many tools concurrently.
    Bounded(Jobs),
}

/// A named resource shared by tools that must not overlap.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LockName(pub Box<str>);

/// How a tool may overlap with other tools when checks run concurrently.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Isolation {
    /// May run alongside any non-exclusive tool.
    #[default]
    Shared,
    /// Never runs alongside another tool naming the same resource.
    Locked(LockName),
    /// Runs alone, with no other tool running at the same time.
    Exclusive,
}

/// When a changed-path check selects a tool from its requested groups.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// Every changed-path check.
    Always,
    /// Only a change to a path matching this manifest-relative Git glob.
    Glob(Pathspec),
}

/// One tool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tool {
    /// Its id, which keys its violations.
    pub id: ToolId,
    /// The manifest-relative Git glob that selects this tool in a changed-path check.
    /// A tool without a target participates in every check of its groups.
    pub target: Target,
    /// What runs it.
    pub run: Argv,
    /// What fixes what it reports.
    pub fix: Fix,
    /// What its run is read as.
    pub output: Output,
    /// What it is for.
    pub groups: Vec<Group>,
    /// How long it may run.
    pub timeout: Seconds,
    /// How far from its best each measure of its Bencher Metric Format, named by its slug, may move before the run fails: a
    /// measure the file does not name is held to its best.
    pub tolerance: BTreeMap<MeasureName, Percent>,
    /// Whether lower or higher values are better for each named measure of its Bencher Metric Format: a measure the file does
    /// not name defaults to [`Direction::LowerIsBetter`].
    pub direction: BTreeMap<MeasureName, Direction>,
    /// How this tool may overlap with other tools when checks run concurrently.
    pub isolation: Isolation,
}

/// The name of a git hook as the command line gives it, before it is known to be one.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HookWord(pub Box<str>);

/// The name of a git hook: one a git client runs.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HookName(pub Box<str>);

/// Whether a [`HookName`] is a safe single-segment git hook name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookValidity {
    /// Non-empty, neither `.` nor `..`, using only ASCII alphanumeric characters, `-`, `_`, or `.`.
    Valid,
    /// Empty, dot-segment, path separator, NUL, whitespace, or other unsafe character.
    Invalid,
}

/// The hooks that are mapped, listed for a refusal to name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HookList(pub Box<str>);

/// A git hook and the groups the check it runs selects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hook {
    /// The hook.
    pub name: HookName,
    /// The groups its check runs.
    pub groups: Vec<Group>,
}

/// A glob of directories, relative to the workspace root, that each hold a member product's `asymptote.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Member(pub Box<str>);

/// Whether a [`Member`] pattern is a safe relative glob inside the workspace root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberValidity {
    /// Non-empty relative path/glob without `..`, `**`, backslashes, or root/drive prefixes.
    Valid,
    /// Empty, absolute, drive-prefixed, backslash-containing, parent-traversing, or recursive (`**`).
    Invalid,
}

/// A release of asymptote, as `asymptote --version` names it: `0.1.0`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version(pub Box<str>);

/// Whether a manifest pins the asymptote a repository needs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Pin {
    /// It names none.
    #[default]
    Unpinned,
    /// It names this one.
    Pinned(Version),
}

/// One numeric part of a version's `MAJOR.MINOR.PATCH`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VersionPart(pub u64);

/// The text of a pre-release: what follows a version's first `-`, up to any `+`, never empty.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PreReleaseTag(pub Box<str>);

/// Whether a version names a pre-release.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PreRelease {
    /// It names this one.
    Named(PreReleaseTag),
    /// It is a release.
    Absent,
}

/// A version read into its parts, build metadata dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// Its numeric parts, as many as it writes.
    pub numbers: Vec<VersionPart>,
    /// Its pre-release, or that it is a release.
    pub pre: PreRelease,
}

/// Whether an installed version meets a pin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Satisfaction {
    /// It does.
    Met,
    /// It does not.
    Unmet,
}

/// A product's `asymptote.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    /// The asymptote version the repository needs, which the workspace root declares.
    pub asymptote: Pin,
    /// Maximum number of tools to run concurrently; [`JobLimit::Serial`] when omitted.
    pub jobs: JobLimit,
    /// Its tools, in the order they run.
    pub tools: Vec<Tool>,
    /// The members of the workspace it is the root of; none for a product that is not.
    pub members: Vec<Member>,
    /// The hooks it maps to groups, when it is the workspace root; none when it has no `[hooks]` table.
    pub hooks: Vec<Hook>,
}

/// Whether the nearest `asymptote.toml` is one product or a workspace root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// It is one product.
    Product,
    /// It names members: its own tools, then each member's.
    Workspace,
}

/// A product's path from the workspace root: `.` for the root itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProductPath(pub Box<str>);

/// One product a ratchet command reaches, and the service that answers for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reached<S> {
    /// Its path from the workspace root: `.` for the root itself.
    pub path: ProductPath,
    /// Its root.
    pub root: ProductRoot,
    /// The service over its own ports.
    pub service: S,
}

/// The products a ratchet command reaches from where it runs: `check`, `up` and `down` reach the same ones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reach<S> {
    /// Whether it is one product or a workspace.
    pub layout: Layout,
    /// The products, the root's own tools first, then each member by path.
    pub products: Vec<Reached<S>>,
}

//! The types of the `check` use case: plain data, public fields and derives, with no constructor and no inherent impl.

use tastemaker_values::domain::files::types::MachinePath;
use tastemaker_values::domain::findings::types::Report;
use tastemaker_values::domain::paths::types::RepoPath;

/// Whether a check rewrites the lock when it is stale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fixing {
    /// A stale lock refuses the check.
    Report,
    /// A stale lock is rewritten, and the check goes on.
    Fix,
}

/// A rule or check selector passed with `--rule`: matches an exact printed id or a trailing `/<segment>`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuleFilter(pub Box<str>);

/// What `check` is asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckRequest {
    /// Where to look for the workspace: this directory, then its ancestors.
    pub start: MachinePath,
    /// Only the findings at or beneath these paths are reported; none means every finding.
    pub within: Vec<RepoPath>,
    /// Only the rules or checks matching these ids are evaluated and reported; none means every rule.
    pub rules: Vec<RuleFilter>,
    /// Whether a stale lock is rewritten.
    pub fixing: Fixing,
    /// Whether the check writes its lock, or `-n/--dry-run` only says it would.
    pub writing: tastemaker_values::domain::writing::types::Writing,
}

/// Whether the lock was rewritten.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockOutcome {
    /// It was current.
    Current,
    /// It was stale or missing, and was rewritten.
    Rewritten,
    /// It was stale or missing, and `-n/--dry-run` kept it as it was: it would be rewritten.
    Planned,
}

/// What `check` answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckReport {
    /// What it found.
    pub report: Report,
    /// The repository's root on the machine, which a SARIF log's paths are relative to.
    pub repository: MachinePath,
    /// Whether the lock was rewritten.
    pub lock: LockOutcome,
}

/// Where the lint call reads: the repository's root, and the files of the corpus.
#[derive(Debug)]
pub struct LintInputs<'a> {
    /// The repository's root.
    pub root: &'a MachinePath,
    /// The files of the corpus.
    pub files: &'a [RepoPath],
}

/// The plan a run prepared, with what it was made from: the lock the load made, what loading found, and the definition
/// files it read.
#[derive(Debug)]
pub struct PreparedPlan {
    /// The plan.
    pub plan: tastemaker_values::domain::applications::types::Plan,
    /// The lock the load made, its packages.
    pub lock: Vec<tastemaker_values::domain::packages::types::LockedPackage>,
    /// What loading found: the format findings and the variables'.
    pub findings: Vec<tastemaker_values::domain::findings::types::Finding>,
    /// The definition files read, each in its package.
    pub read: Vec<crate::domain::loading::types::ReadFile>,
}

/// What a walk of the workspace listed: every file, its symbolic links among them, and the links alone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    /// The files, sorted.
    pub files: Vec<RepoPath>,
    /// The symbolic links, sorted.
    pub links: Vec<RepoPath>,
}

/// Whether two sorted file inventories hold identical locations and content digests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InventoryMatch {
    /// Every file matches in location and digest (and stamp when unreadable).
    Same,
    /// At least one file was added, removed, or changed.
    Different,
}

//! Contract for the `module_tree` domain concept.

use super::types::{Facts, Segment};
use crate::domain::paths::types::RepoPath;
use std::collections::BTreeSet;

/// Operations provided by the `module_tree` domain concept.
pub(crate) trait ModuleTree {
    /// The files that own the longest module prefix of `written`, seen from `module`.
    fn resolve<'a>(
        &self,
        tree: &'a super::types::ModuleTree,
        module: &[Segment],
        written: &[Segment],
    ) -> Option<&'a [RepoPath]>;

    /// The leading segments of `written`, a path from the crate root of `tree`, another crate may name.
    fn exported<'w>(
        &self,
        tree: &super::types::ModuleTree,
        written: &'w [Segment],
    ) -> &'w [Segment];

    /// The tree of the crate rooted at `root`, of the package in `package`, its module files found among `files`.
    fn tree<'f>(
        &self,
        files: &BTreeSet<RepoPath>,
        package: &RepoPath,
        root: &RepoPath,
        facts_of: &(impl Fn(&RepoPath) -> Option<&'f Facts> + Sync),
    ) -> super::types::ModuleTree;
}

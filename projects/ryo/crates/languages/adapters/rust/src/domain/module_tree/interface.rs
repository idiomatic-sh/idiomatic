//! Contract for the `module_tree` domain concept.

use super::types::{ModuleFacts, ModuleSegment};
use crate::domain::paths::types::RepoPath;
use std::collections::BTreeSet;

/// Operations provided by the `module_tree` domain concept.
pub(crate) trait ModuleTree {
    /// The files that own the longest module prefix of `written`, seen from `module`.
    fn resolve<'a>(
        &self,
        tree: &'a super::types::ModuleTree,
        module: &[ModuleSegment],
        written: &[ModuleSegment],
    ) -> Option<&'a [RepoPath]>;

    /// The leading segments of `written`, a path from the crate root of `tree`, another crate may name.
    fn exported<'w>(
        &self,
        tree: &super::types::ModuleTree,
        written: &'w [ModuleSegment],
    ) -> &'w [ModuleSegment];
    /// A crate-tree builder selected when the provider links.
    type Builder<I: ryo_language::Instruments>: BuildTree;
    /// Bind the kit for all of the project's crate roots.
    fn builder<I>(&self, instruments: I) -> Self::Builder<I>
    where
        I: ryo_language::Instruments;
}

/// Draw a single crate's module tree from the run's kept files.
pub(crate) trait BuildTree {
    /// The tree of the crate rooted at `root`, of the package in `package`, its module files found among `files`.
    fn tree<'f>(
        &self,
        files: &BTreeSet<RepoPath>,
        package: &RepoPath,
        root: &RepoPath,
        facts_of: &(impl Fn(&RepoPath) -> Option<&'f ModuleFacts> + Sync),
    ) -> super::types::ModuleTree;
}

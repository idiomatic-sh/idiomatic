//! Contract for the `module_tree` domain concept.
use super::types::{ModuleSegment, ModuleSources, ModuleTree as ModuleTreeData};
use crate::domain::paths::types::RepoPath;
use std::collections::BTreeSet;

/// Operations provided by the `module_tree` domain concept.
pub(crate) trait ModuleTreeServicePort {
    /// The files that own the longest module prefix of `written`, seen from `module`.
    fn resolve<'a>(
        &self,
        tree: &'a ModuleTreeData,
        module: &[ModuleSegment],
        written: &[ModuleSegment],
    ) -> Option<&'a [RepoPath]>;

    /// The leading segments of `written`, a path from the crate root of `tree`, another crate may name.
    fn exported<'w>(
        &self,
        tree: &ModuleTreeData,
        written: &'w [ModuleSegment],
    ) -> &'w [ModuleSegment];

    /// The tree of the crate rooted at `root`, of the package in `package`, its module files found among `files`.
    fn tree(
        &self,
        files: &BTreeSet<RepoPath>,
        package: &RepoPath,
        root: &RepoPath,
        sources: ModuleSources<'_>,
    ) -> ModuleTreeData;
}

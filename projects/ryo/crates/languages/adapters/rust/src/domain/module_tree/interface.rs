//! Contract for the `module_tree` domain concept.
use super::types::{ModuleResolution, ModuleSegment, ModuleSources, ModuleTree as ModuleTreeData};
use crate::domain::paths::types::{RepoPath, RepoPathSet};

/// Operations provided by the `module_tree` domain concept.
pub(crate) trait ModuleTreeServicePort {
    /// The files that own the longest module prefix of `written`, seen from `module`.
    fn resolve<'a>(
        &self,
        tree: &'a ModuleTreeData,
        module: &[ModuleSegment],
        written: &[ModuleSegment],
    ) -> ModuleResolution<'a>;

    /// The leading segments of `written`, a path from the crate root of `tree`, another crate may name.
    fn exported<'w>(
        &self,
        tree: &ModuleTreeData,
        written: &'w [ModuleSegment],
    ) -> &'w [ModuleSegment];

    /// The tree of the crate rooted at `root`, of the package in `package`, its module files found among `files`.
    fn tree(
        &self,
        files: &RepoPathSet,
        package: &RepoPath,
        root: &RepoPath,
        sources: ModuleSources<'_>,
    ) -> ModuleTreeData;
}

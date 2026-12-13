//! Contract for the `module_tree` domain concept.

use super::types::{ModDeclaration, Placing};
use super::types::{ModuleFacts, ModuleSegment};
use crate::domain::paths::interface::Paths;
use crate::domain::paths::types::RepoPath;
use std::collections::BTreeSet;

/// Operations provided by the `module_tree` domain concept.
pub(crate) trait ModuleTree {
    /// The builder bound to the collaborators chosen for this provider.
    type Builder<I: ryo_language::Instruments, P: Paths>: BuildTree;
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
}

/// Draw a single crate's module tree from the run's kept files.
pub(crate) trait BuildTree {
    /// Resolves repository-relative files and directories.
    type Paths;
    /// Measures work on the current project worker.
    type Instruments;
    /// Bind the project worker's path conventions and instrumentation.
    fn new(paths: Self::Paths, instruments: Self::Instruments) -> Self;
    /// What a file declares, as the module it declares and where that module's own children and `#[path]` are relative to, given
    /// the module the file is and the directory its children resolve under.
    fn placed(
        &self,
        declared: &ModDeclaration,
        file: &RepoPath,
        module: &[ModuleSegment],
        base: &RepoPath,
    ) -> Placing;
    /// The tree of the crate rooted at `root`, of the package in `package`, its module files found among `files`.
    fn draw<'f>(
        &self,
        files: &BTreeSet<RepoPath>,
        package: &RepoPath,
        root: &RepoPath,
        facts_of: &(impl Fn(&RepoPath) -> Option<&'f ModuleFacts> + Sync),
    ) -> super::types::ModuleTree;
    /// Follows every module `file` declares as module `module`, its children resolving under `base`. `active` is the chain of files
    /// being visited: a file declaring itself, directly or through `#[path]`, is a cycle; a file placed twice under different modules is not.
    fn visit<'f>(
        &self,
        files: &BTreeSet<RepoPath>,
        tree: &mut super::types::ModuleTree,
        active: &mut Vec<RepoPath>,
        file: &RepoPath,
        location: super::types::ModuleLocation<'_>,
        facts_of: &(impl Fn(&RepoPath) -> Option<&'f ModuleFacts> + Sync),
    );
    /// The tree of the crate rooted at `root`, of the package in `package`, its module files found among `files`.
    fn tree<'f>(
        &self,
        files: &BTreeSet<RepoPath>,
        package: &RepoPath,
        root: &RepoPath,
        facts_of: &(impl Fn(&RepoPath) -> Option<&'f ModuleFacts> + Sync),
    ) -> super::types::ModuleTree;
}

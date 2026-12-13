//! Contract for the `links` domain concept.

use crate::domain::dependencies::interface::Batch;
use crate::domain::fact_notes::interface::FactNotes;
use crate::domain::module_tree::interface::ModuleTree as ResolveModules;
use crate::domain::package_index::interface::PackageIndex;
use crate::domain::paths::interface::Paths;

use std::collections::{BTreeMap, BTreeSet};

use super::types::{Drawn, Examination, Externs, LinkRun, Linked, Placed, SourceDependencyLink};
use crate::domain::fact_notes::types::Note;
use crate::domain::module_tree::types::{ModuleFacts, ModuleSegment, ModuleTree, Unfollowed};
use crate::domain::package_index::types::{Index, ListIndex, Package};
use crate::domain::packages::types::Packages;
use crate::domain::paths::types::RepoPath;
use ryo_language::FilePath;

/// Operations provided by the `links` domain concept.
pub(crate) trait Links {
    /// Bind this link policy to the package and dependency readers used in projections.
    type Readers<
        P: crate::domain::packages::interface::Packages + Send + Sync + 'static,
        D: crate::domain::dependencies::interface::Dependencies + Send + Sync + 'static,
    >: RowReaders;

    /// The merger bound to the collaborators chosen for this provider.
    type Merger<
        I: ryo_language::Instruments,
        N: FactNotes,
        P: Paths,
        D: Batch,
        X: PackageIndex,
        M: ResolveModules,
    >: MergeLinks;

    /// The place of a file among the repository's, as the number the rows hold it by.
    fn file_id(&self, place: ListIndex) -> ryo_language::FileId;

    /// Where the path of a link is written.
    fn link_span(&self, link: &SourceDependencyLink) -> ryo_language::ByteSpan;

    /// The modules that could not be followed in any of the trees, each once.
    fn gaps_in(&self, trees: &BTreeMap<RepoPath, Vec<ModuleTree>>) -> Vec<Unfollowed>;

    /// The names the modules declared in one file bear, from the notes the parse left of it.
    fn declared_in(&self, note: &Note<'_>) -> Vec<ModuleSegment>;
}

/// Combines completed per-file work into one project result.
pub(crate) trait MergeLinks {
    /// Resolves repository-relative files and directories.
    type Paths;
    /// Resolves dependency declarations for this pass.
    type Dependencies;
    /// Maps source files to owning packages.
    type Index;
    /// Resolves paths within a crate.
    type Modules;
    /// Reads module declarations from file notes.
    type Notes;
    /// Measures work on the current project worker.
    type Instruments;
    /// Assemble one link worker with the project’s readers and resolver.
    fn new(
        paths: Self::Paths,
        dependencies: Self::Dependencies,
        index: Self::Index,
        modules: Self::Modules,
        notes: Self::Notes,
        instruments: Self::Instruments,
    ) -> Self;
    /// The package of each file of the repository, from what the manifests declared: the innermost one that holds it, by its manifest.
    fn packaged_in(
        &self,
        files: &[FilePath],
        indexed: crate::domain::package_index::types::IndexedProject,
    ) -> Vec<Placed>;

    /// The dependencies of one file and whether it was analyzed.
    fn examine(
        &self,
        run: LinkRun<'_>,
        packages: &Index,
        trees: &BTreeMap<RepoPath, Vec<ModuleTree>>,
        externs: &Externs,
        place: ListIndex,
        file: &FilePath,
    ) -> Examination;

    /// The libraries of the repository each package depends on, by the name its code writes for each.
    fn externs_in(&self, packages: &Packages) -> Externs;

    /// The facts of one file, from the notes the parse left of it: a path that starts with a name in `names` names a module.
    fn facts_in(&self, note: &Note<'_>, names: &BTreeSet<ModuleSegment>) -> ModuleFacts;

    /// The module trees of the crate roots of one package, drawn from the facts of its files: the package's directory and its trees.
    fn draw(&self, run: LinkRun<'_>, package: &Package) -> Drawn;

    /// What linking came to, from the gaps and the examination of each file, in the order of the files.
    fn merged(&self, run: LinkRun<'_>, gaps: Vec<Unfollowed>, examined: Vec<Examination>)
    -> Linked;
}

/// Collaborators retained by the manifest readers for a resolved project.
pub(crate) trait RowReaders: Send + Sync + 'static {
    /// Cargo diagnostics and symbol interning.
    fn packages(&self) -> &impl crate::domain::packages::interface::Packages;
    /// Dependency field formatting.
    fn dependencies(&self) -> &impl crate::domain::dependencies::interface::Dependencies;
    /// Project file and span identities.
    fn links(&self) -> &impl Links;
}

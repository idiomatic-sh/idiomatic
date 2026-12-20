//! Contract for the `links` domain concept.
use super::types::{
    Drawn, Examination, FileExaminations, LinkRun, Linked, PackageModuleTrees, PlacedFiles,
};
use crate::domain::dependencies::types::Externs;
use crate::domain::fact_notes::types::Note;
use crate::domain::module_tree::types::{
    ModuleFacts, ModuleSegmentList, ModuleSegmentSet, UnfollowedModules,
};
use crate::domain::package_index::types::{Index, IndexedProject, ListIndex};
use crate::domain::packages::types::Packages;
use crate::domain::rust_targets::types::Package;
use ryo_language::author::types::FilePath;

/// Operations provided by the `links` domain concept.
pub(crate) trait LinksServicePort {
    /// The modules that could not be followed in any of the trees, each once.
    fn gaps_in(&self, trees: &PackageModuleTrees) -> UnfollowedModules;

    /// The names the modules declared in one file bear, from the notes the parse left of it.
    fn declared_in(&self, note: &Note<'_>) -> ModuleSegmentList;
    /// The package of each file of the repository, from what the manifests declared: the innermost one that holds it, by its manifest.
    fn packaged_in(&self, files: &[FilePath], indexed: IndexedProject) -> PlacedFiles;

    /// The dependencies of one file and whether it was analyzed.
    fn examine(
        &self,
        run: LinkRun<'_>,
        packages: &Index,
        trees: &PackageModuleTrees,
        externs: &Externs,
        place: ListIndex,
        file: &FilePath,
    ) -> Examination;

    /// The libraries of the repository each package depends on, by the name its code writes for each.
    fn externs_in(&self, packages: &Packages) -> Externs;

    /// The facts of one file, from the notes the parse left of it: a path that starts with a name in `names` names a module.
    fn facts_in(&self, note: &Note<'_>, names: &ModuleSegmentSet) -> ModuleFacts;

    /// The module trees of the crate roots of one package, drawn from the facts of its files: the package's directory and its trees.
    fn draw(&self, run: LinkRun<'_>, package: &Package) -> Drawn;

    /// What linking came to, from the gaps and the examination of each file, in the order of the files.
    fn merged(
        &self,
        run: LinkRun<'_>,
        gaps: UnfollowedModules,
        examined: FileExaminations,
    ) -> Linked;
}

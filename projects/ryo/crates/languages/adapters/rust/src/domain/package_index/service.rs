//! The packages of a repository as extents of directories: which package holds a file, and which files belong to a package at all.

use crate::domain::paths::interface::Paths as _;
use crate::domain::paths::service::PathsService;
use std::collections::{BTreeMap, BTreeSet};

use super::types::{
    ExtentReach, Index, IndexedProject, ListIndex, Package, PackageDirectory, PackageIndexBuilder,
};
use crate::domain::rust_targets::interface::{Batch as _, RustTargets as _};
use crate::domain::rust_targets::service::RustTargetsService;

use crate::domain::paths::types::Lying;
use crate::domain::paths::types::RepoPath;
use ryo_language::{Count, FilePath};

/// Whether `file` is in the directory `package`.
/// How many directories deep a path is.
fn depth(path: &RepoPath) -> Count {
    Count::from(path.split('/').filter(|part| !part.is_empty()).count())
}

/// The package `file` belongs to: the innermost one whose directory holds it. A target a package declares outside its own
/// directory brings that target's directory into the package, as deep as it lies; a package's own directory wins a tie.
#[must_use = "discarding the returned value drops computed data"]
fn package_of<'a>(index: &'a Index, file: &RepoPath) -> Option<&'a RepoPath> {
    index
        .extents
        .iter()
        .filter(|extent| PathsService.within(file, &extent.directory) == Lying::Within)
        .max_by_key(|extent| (depth(&extent.directory), extent.reach))
        .and_then(|extent| index.directories.get(extent.package.0))
        .map(|package| &package.directory)
}

/// The files that belong to some package: all but those under a directory a workspace writes its outputs to.
#[must_use = "discarding the returned value drops computed data"]
fn kept_files(files: &[FilePath], outputs: &[RepoPath]) -> BTreeSet<RepoPath> {
    files
        .iter()
        .map(|file| RepoPath(file.as_ref().into()))
        .filter(|file| {
            !outputs
                .iter()
                .any(|each| !each.is_empty() && PathsService.within(file, each) == Lying::Within)
        })
        .collect()
}

/// Stateless service implementing `PackageIndex`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PackageIndexService;

impl super::interface::PackageIndex for PackageIndexService {
    type Builder<I: ryo_language::Instruments> = PackageIndexBuilder<I>;

    fn builder<I>(&self, instruments: I) -> Self::Builder<I>
    where
        I: ryo_language::Instruments,
    {
        PackageIndexBuilder { instruments }
    }

    fn package_of<'a>(&self, index: &'a Index, file: &RepoPath) -> Option<&'a RepoPath> {
        package_of(index, file)
    }
}

impl<I: ryo_language::Instruments> super::interface::BuildIndex for PackageIndexBuilder<I> {
    fn build(
        &self,
        files: &[FilePath],
        outputs: &[RepoPath],
        roots: &BTreeMap<RepoPath, BTreeSet<RepoPath>>,
    ) -> IndexedProject {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PackageIndexBuilder.build)
            )));
        let kept = kept_files(files, outputs);
        let mut owners = Index::default();
        RustTargetsService.batch(&self.instruments).visit_roots(
            &kept,
            roots,
            |package, declared| {
                let at = ListIndex(owners.directories.len());
                owners.extents.push(PackageDirectory {
                    directory: package.clone(),
                    package: at,
                    reach: ExtentReach::Own,
                });
                owners.extents.extend(
                    declared
                        .iter()
                        .filter(|root| PathsService.within(root, &package) == Lying::Apart)
                        .map(|root| PackageDirectory {
                            directory: PathsService.directory_of(root),
                            package: at,
                            reach: ExtentReach::Target,
                        }),
                );
                owners.directories.push(Package {
                    directory: package,
                    roots: declared,
                });
            },
        );
        let project = IndexedProject { kept, owners };
        self.instruments.leave(start, &[]);
        project
    }
}

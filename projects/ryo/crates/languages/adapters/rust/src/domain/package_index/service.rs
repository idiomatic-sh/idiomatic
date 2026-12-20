//! The packages of a repository as extents of directories: which package holds a file, and which files belong to a package at all.
use super::interface::PackageIndexServicePort;
use super::types::{
    ExtentReach, Index, IndexedProject, ListIndex, OwningPackage, PackageDirectory,
};
use crate::domain::paths::interface::PathsServicePort as Paths;
use crate::domain::paths::types::{Lying, RepoPath, RepoPathSet};
use crate::domain::rust_targets::interface::BatchServicePort as Batch;
use crate::domain::rust_targets::types::{Package, PackageTargetRoots};
use ryo_language::Count;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::author::types::FilePath;

/// How many directories deep a path is.
fn depth(path: &RepoPath) -> Count {
    Count::from(path.split('/').filter(|part| !part.is_empty()).count())
}

/// Package ownership and target discovery bound to one worker.
#[derive(Debug)]
pub(super) struct PackageIndexService<I, P, T> {
    /// Worker that requested the index.
    instruments: I,
    /// Repository path semantics.
    paths: P,
    /// Finds the declared and present target roots.
    targets: T,
}

impl<I: Instruments, P: Paths, T: Batch> PackageIndexService<I, P, T> {
    /// Bind both indexing passes to the provider's selections.
    pub(super) const fn new(paths: P, targets: T, instruments: I) -> Self {
        Self {
            instruments,
            paths,
            targets,
        }
    }
}
impl<I: Instruments, P: Paths, T: Batch> PackageIndexServicePort for PackageIndexService<I, P, T> {
    fn package_of<'a>(&self, index: &'a Index, file: &RepoPath) -> OwningPackage<'a> {
        OwningPackage::from(
            index
                .extents
                .iter()
                .filter(|extent| self.paths.within(file, &extent.directory) == Lying::Within)
                .max_by_key(|extent| (depth(&extent.directory), extent.reach))
                .and_then(|extent| index.directories.get(extent.package.0))
                .map(|package| &package.directory),
        )
    }
    fn build(
        &self,
        files: &[FilePath],
        outputs: &[RepoPath],
        roots: &PackageTargetRoots,
    ) -> IndexedProject {
        // Retain the historical measurement identity of the index build.
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(PackageIndexBuilder.build)
        )));
        let kept: RepoPathSet = files
            .iter()
            .map(|file| RepoPath(file.as_ref().into()))
            .filter(|file| {
                !outputs
                    .iter()
                    .any(|each| !each.is_empty() && self.paths.within(file, each) == Lying::Within)
            })
            .collect();
        let directories = self.targets.visit_roots(&kept, roots).0;
        let mut owners = Index {
            directories,
            extents: Vec::new(),
        };
        for (
            position,
            Package {
                directory: package,
                roots: declared,
            },
        ) in owners.directories.iter().enumerate()
        {
            let at = ListIndex(position);
            owners.extents.push(PackageDirectory {
                directory: package.clone(),
                package: at,
                reach: ExtentReach::Own,
            });
            owners.extents.extend(
                declared
                    .iter()
                    .filter(|root| self.paths.within(root, package) == Lying::Apart)
                    .map(|root| PackageDirectory {
                        directory: self.paths.directory_of(root),
                        package: at,
                        reach: ExtentReach::Target,
                    }),
            );
        }
        let project = IndexedProject { kept, owners };
        self.instruments.leave(start, &[]);
        project
    }
}

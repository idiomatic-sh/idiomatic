//! The packages of a repository as extents of directories: which package holds a file, and which files belong to a package at all.

use crate::domain::paths::interface::Paths;
use std::collections::{BTreeMap, BTreeSet};

use super::types::{ExtentReach, Index, IndexedProject, ListIndex, Package, PackageDirectory};
use crate::domain::rust_targets::interface::Batch;

use crate::domain::paths::types::Lying;
use crate::domain::paths::types::RepoPath;
use ryo_language::{Count, FilePath};

/// How many directories deep a path is.
fn depth(path: &RepoPath) -> Count {
    Count::from(path.split('/').filter(|part| !part.is_empty()).count())
}

/// Package ownership and target discovery bound to one worker.
#[derive(Debug)]
pub(crate) struct PackageIndexService<I, P, T> {
    /// Worker that requested the index.
    instruments: I,
    /// Repository path semantics.
    paths: P,
    /// Finds the declared and present target roots.
    targets: T,
}

impl<I: ryo_language::Instruments, P: Paths, T: Batch> PackageIndexService<I, P, T> {
    /// Bind both indexing passes to the provider's selections.
    pub(crate) const fn new(paths: P, targets: T, instruments: I) -> Self {
        Self {
            instruments,
            paths,
            targets,
        }
    }
}
impl<I: ryo_language::Instruments, P: Paths, T: Batch> super::interface::PackageIndex
    for PackageIndexService<I, P, T>
{
    fn package_of<'a>(&self, index: &'a Index, file: &RepoPath) -> Option<&'a RepoPath> {
        index
            .extents
            .iter()
            .filter(|extent| self.paths.within(file, &extent.directory) == Lying::Within)
            .max_by_key(|extent| (depth(&extent.directory), extent.reach))
            .and_then(|extent| index.directories.get(extent.package.0))
            .map(|package| &package.directory)
    }
    fn build(
        &self,
        files: &[FilePath],
        outputs: &[RepoPath],
        roots: &BTreeMap<RepoPath, BTreeSet<RepoPath>>,
    ) -> IndexedProject {
        // Retain the historical measurement identity of the index build.
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PackageIndexBuilder.build)
            )));
        let kept = files
            .iter()
            .map(|file| RepoPath(file.as_ref().into()))
            .filter(|file| {
                !outputs
                    .iter()
                    .any(|each| !each.is_empty() && self.paths.within(file, each) == Lying::Within)
            })
            .collect();
        let mut owners = Index::default();
        self.targets.visit_roots(&kept, roots, |package, declared| {
            let at = ListIndex(owners.directories.len());
            owners.extents.push(PackageDirectory {
                directory: package.clone(),
                package: at,
                reach: ExtentReach::Own,
            });
            owners.extents.extend(
                declared
                    .iter()
                    .filter(|root| self.paths.within(root, &package) == Lying::Apart)
                    .map(|root| PackageDirectory {
                        directory: self.paths.directory_of(root),
                        package: at,
                        reach: ExtentReach::Target,
                    }),
            );
            owners.directories.push(Package {
                directory: package,
                roots: declared,
            });
        });
        let project = IndexedProject { kept, owners };
        self.instruments.leave(start, &[]);
        project
    }
}

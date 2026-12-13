//! The `packages` service: the manifests of a repository read as Cargo reads them, with no IO and no ports: which workspace holds
//! each package, the source file of each target, the dependencies between packages by path, and where the outputs go.

use crate::domain::dependencies::types::Dependency;
use crate::domain::paths::interface::Paths as _;
use crate::domain::paths::service::PathsService;
use crate::domain::rust_targets::types::Library;
use crate::domain::workspaces::types::Exclusion;
use std::collections::{BTreeMap, BTreeSet};

use super::constants::OUTPUTS;
use super::errors::PackagesError;
use super::types::{
    Analysis, Cause, Diagnosed, PackageReader, PackageRefusal, Packages, Stage,
    WorkspacePackageMembership,
};

use crate::domain::dependencies::types::{DeclaredDependency, Shared};
use crate::domain::package_index::types::ListIndex;
use crate::domain::paths::constants::{MANIFEST, SEPARATOR};

use crate::domain::paths::types::Section;
use crate::domain::paths::types::{Placement, Relative, RepoPath};

use crate::domain::rust_targets::types::Inheritance;
use crate::domain::rust_targets::types::Manifest;

use crate::domain::workspaces::types::{Looking, Reason, WorkspaceConfiguration};

impl<
    I: ryo_language::Instruments,
    P: crate::domain::paths::interface::Paths,
    W: crate::domain::workspaces::interface::Workspaces + crate::domain::workspaces::interface::Inputs,
    T: crate::domain::rust_targets::interface::DiscoverTargets,
    D: crate::domain::dependencies::interface::ReadDeclarations,
> PackageReader<I, P, W, T, D>
{
    /// Bind a complete Cargo discovery pass at the provider root.
    pub(crate) const fn new(
        instruments: I,
        paths: P,
        workspaces: W,
        targets: T,
        dependencies: D,
    ) -> Self {
        Self {
            paths,
            workspaces,
            targets,
            dependencies,
            instruments,
        }
    }
    /// Where the outputs of the workspace in `directory` go, relative to the root when they go inside it: where the nearest configuration
    /// that names a directory for them says, else `target` in the workspace's directory.
    fn output_of(&self, looking: &mut Looking, directory: &RepoPath) -> Option<RepoPath> {
        let placed = self
            .workspaces
            .configurations_above(looking, directory)
            .into_iter()
            .find_map(|WorkspaceConfiguration { target_dir }| match target_dir {
                Section::Present(placement) => Some(placement),
                Section::Absent => None,
            })
            .unwrap_or_else(|| {
                self.paths
                    .lexical_join(directory, &Relative(OUTPUTS.into()))
                    .map_or(Placement::Outside, Placement::Inside)
            });
        match placed {
            Placement::Inside(path) => Some(path),
            Placement::Outside => None,
        }
    }

    /// The manifest of the workspace the package at `candidate` is in: its own when it is in none or is left out of the one above it.
    ///
    /// # Errors
    ///
    /// `NotAMember` when a workspace above it neither holds it nor leaves it out, `NoWorkspaceToInheritFrom` when it takes a value from a
    /// workspace it is not in, `Workspaces` when the workspace cannot be read.
    fn workspace_root(
        &self,
        looking: &mut Looking,
        candidate: &RepoPath,
        manifest: &Manifest,
    ) -> Result<RepoPath, PackagesError> {
        let mut root = self
            .workspaces
            .root_of(looking, candidate)
            .unwrap_or_else(|| candidate.clone());
        if root != *candidate {
            let workspace = self.workspaces.members_of(looking, &root)?;
            if workspace.members.contains(candidate) {
                return Ok(root);
            }
            let left_out = matches!(&workspace.root.workspace,Section::Present(section)
            if self.workspaces.excluded(section,&self.paths.directory_of(&root), &self.paths.directory_of(candidate)) == Exclusion::Excluded);
            if !left_out {
                return Err(PackagesError::NotAMember);
            }
            root = candidate.clone();
        }
        if root == *candidate
            && matches!(manifest.workspace, Section::Absent)
            && manifest.inherits == Inheritance::Workspace
        {
            return Err(PackagesError::NoWorkspaceToInheritFrom);
        }
        Ok(root)
    }

    /// The dependency a member's manifest declares, as the packages hold it: from the member's manifest.
    fn dependency_of(member: &RepoPath, dependency: DeclaredDependency) -> Dependency {
        Dependency {
            source: member.clone(),
            target: dependency.target,
            origin: dependency.origin,
            binding: dependency.binding,
            package: dependency.package,
            kind: dependency.kind,
            condition: dependency.condition,
            optional: dependency.optional,
            requirement: dependency.requirement,
            checkout: dependency.checkout,
            inheritance: dependency.inheritance,
            replacement: dependency.replacement,
        }
    }

    /// What the manifests of the repository declare. `manifests` are the paths of the files named `Cargo.toml`.
    #[must_use = "discarding the returned value drops computed data"]
    fn discover(&self, manifests: &[RepoPath], looking: &mut Looking) -> Packages {
        let mut candidates: Vec<&RepoPath> = manifests
            .iter()
            .filter(|path| *self.paths.name_of(path).0 == *MANIFEST)
            .collect();
        candidates.sort_by_key(|path| (path.split(SEPARATOR).count(), (*path).clone()));
        let mut covered: BTreeSet<RepoPath> = BTreeSet::new();
        let mut packages = Packages::default();
        for candidate in candidates {
            if covered.contains(candidate) {
                continue;
            }
            let refuse = |reason: Reason| PackageRefusal {
                manifest: candidate.clone(),
                reason,
            };
            let manifest = match self.workspaces.load(looking, candidate) {
                Ok(manifest) => manifest,
                Err(reason) => {
                    packages.refused.push(refuse(reason));
                    continue;
                }
            };
            let root = match self.workspace_root(looking, candidate, &manifest) {
                Ok(root) => root,
                Err(error) => {
                    packages
                        .refused
                        .push(refuse(Reason(error.to_string().into())));
                    continue;
                }
            };
            let workspace = match self.workspaces.members_of(looking, &root) {
                Ok(workspace) => workspace,
                Err(error) => {
                    packages
                        .refused
                        .push(refuse(Reason(error.to_string().into())));
                    continue;
                }
            };
            let members = workspace.members;
            let root_directory = self.paths.directory_of(&root);
            packages
                .outputs
                .extend(self.output_of(looking, &root_directory));
            covered.extend(members.iter().cloned());
            for member in &members {
                self.record_member(
                    looking,
                    &root,
                    &root_directory,
                    &workspace.root,
                    member,
                    &mut packages,
                );
            }
            covered.extend([root]);
        }
        packages.outputs.sort();
        packages.outputs.dedup();
        packages.members.sort();
        packages.members.dedup();
        packages.dependencies.sort();
        packages.dependencies.dedup();
        packages.refused.sort();
        packages
    }

    /// Records targets, library, membership, and dependencies for one workspace `member`.
    fn record_member(
        &self,
        looking: &mut Looking,
        root: &RepoPath,
        root_directory: &RepoPath,
        root_manifest: &Manifest,
        member: &RepoPath,
        packages: &mut Packages,
    ) {
        let Ok(each) = self.workspaces.load(looking, member) else {
            return;
        };
        let Section::Present(package) = &each.package else {
            return;
        };
        let directory = self.paths.directory_of(member);
        packages
            .roots
            .entry(directory.clone())
            .or_default()
            .extend(
                self.targets
                    .targets_of(&directory, &each, package, &mut looking.directories),
            );
        if let Some(lib_root) =
            self.targets
                .library_of(&directory, &each, package, &mut looking.directories)
        {
            drop(packages.libraries.insert(
                member.clone(),
                Library {
                    root: lib_root,
                    name: self.targets.library_name(&each, package),
                },
            ));
        }
        packages.members.push(WorkspacePackageMembership {
            workspace: root.clone(),
            package: member.clone(),
        });
        let shared = Shared {
            directory: root_directory,
            dependencies: match &root_manifest.workspace {
                Section::Present(workspace) => &workspace.dependencies,
                Section::Absent => &[],
            },
            patches: &root_manifest.patches,
        };
        for dependency in
            self.dependencies
                .declared_of(&directory, &each, shared, &mut looking.platforms)
        {
            packages
                .dependencies
                .push(Self::dependency_of(member, dependency));
        }
    }
}

/// The name `text` as a name made after the files were read: the manifests' texts are in no file's bytes.
fn named(
    symbols: &mut ryo_language::Symbols,
    text: ryo_language::NameText<'_>,
) -> ryo_language::Symbol {
    ryo_language::SymbolTable::intern_derived(
        &ryo_language::SymbolTableService,
        symbols,
        ryo_language::ByteSlice::from(&[][..]),
        text,
    )
}

/// Why a manifest Cargo refused leaves the rows of a relation partly read.
#[must_use = "discarding the returned value drops computed data"]
fn refusal_cause(refusal: &PackageRefusal) -> Cause {
    Cause::Refused {
        manifest: refusal.manifest.clone(),
        reason: refusal.reason.clone(),
    }
}

/// Whether a refused manifest leaves which workspace holds it unread: one a workspace above it neither holds nor leaves out
/// is in no workspace, which is known; any other refusal leaves it unread.
#[must_use = "discarding the returned value drops computed data"]
fn refused_membership(refusal: &PackageRefusal) -> Analysis {
    if *refusal.reason.0 == *PackagesError::NotAMember.to_string() {
        Analysis::Analyzed
    } else {
        Analysis::Unanalyzed
    }
}

/// The manifests refused that are among the `files` the run lists, which are in the order of their paths, each with the stage it was
/// refused at and what the reader said: a refusal of the workspace not holding the package, or of a value taken from a workspace the
/// package is not in, is of the validation; any other is of the reading.
#[must_use = "discarding the returned value drops computed data"]
fn diagnoses_in(files: &[ryo_language::FilePath], packages: &Packages) -> Vec<Diagnosed> {
    let validated = [
        PackagesError::NotAMember.to_string(),
        PackagesError::NoWorkspaceToInheritFrom.to_string(),
    ];
    packages
        .refused
        .iter()
        .filter_map(|refusal| {
            let Ok(at) = files.binary_search_by(|each| each.as_ref().cmp(&*refusal.manifest.0))
            else {
                return None;
            };
            Some(Diagnosed {
                file: ryo_language::FileId::from(u32::try_from(at).unwrap_or(u32::MAX)),
                stage: if validated.iter().any(|said| **said == *refusal.reason.0) {
                    Stage::Validation
                } else {
                    Stage::Parse
                },
                reason: refusal.reason.clone(),
            })
        })
        .collect()
}

/// Whether the package a dependency is on is held by no workspace that was read: what it declares is missing.
#[must_use = "discarding the returned value drops computed data"]
fn is_unanalyzed(packages: &Packages, dependency: &Dependency) -> Analysis {
    if dependency.target.as_ref().is_none_or(|target| {
        packages
            .members
            .iter()
            .any(|member| &member.package == target)
    }) {
        Analysis::Analyzed
    } else {
        Analysis::Unanalyzed
    }
}

/// The manifests the packages name: the workspaces and their members, the packages that depend and those depended on, and the
/// package of each directory.
#[must_use = "discarding the returned value drops computed data"]
fn named_manifests(packages: &Packages) -> BTreeSet<RepoPath> {
    let members = packages
        .members
        .iter()
        .flat_map(|member| [member.workspace.clone(), member.package.clone()]);
    let dependencies = packages.dependencies.iter().flat_map(|dependency| {
        std::iter::once(dependency.source.clone()).chain(dependency.target.clone())
    });
    let directories = packages
        .roots
        .keys()
        .map(|directory| PathsService.manifest_in(directory));
    members.chain(dependencies).chain(directories).collect()
}

/// The manifests the packages name that are not among the `files` the run lists, which are in the order of their paths: in the
/// order of their paths, they are numbered after the last of the files.
#[must_use = "discarding the returned value drops computed data"]
fn unlisted_among(files: &[ryo_language::FilePath], packages: &Packages) -> Vec<RepoPath> {
    named_manifests(packages)
        .into_iter()
        .filter(|manifest| {
            files
                .binary_search_by(|each| each.as_ref().cmp(&*manifest.0))
                .is_err()
        })
        .collect()
}

/// The number of each manifest the packages name: its place among the `files` the run lists, which are in the order of their paths,
/// or, for a manifest the run does not list, the place it has after them.
#[must_use = "discarding the returned value drops computed data"]
fn numbered(
    files: &[ryo_language::FilePath],
    packages: &Packages,
) -> BTreeMap<RepoPath, ryo_language::FileId> {
    let number =
        |at: ListIndex| ryo_language::FileId::from(u32::try_from(at.0).unwrap_or(u32::MAX));
    let listed = named_manifests(packages)
        .into_iter()
        .filter_map(|manifest| {
            match files.binary_search_by(|each| each.as_ref().cmp(&*manifest.0)) {
                Ok(at) => Some((manifest, number(ListIndex(at)))),
                // The search answers where the manifest would go: the run does not list it.
                Err(_) => None,
            }
        });
    let unlisted = unlisted_among(files, packages)
        .into_iter()
        .enumerate()
        .map(|(after, manifest)| (manifest, number(ListIndex(files.len() + after))));
    listed.chain(unlisted).collect()
}

/// Stateless service implementing `Packages`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PackagesService;

impl super::interface::Packages for PackagesService {
    fn named(
        &self,
        symbols: &mut ryo_language::Symbols,
        text: ryo_language::NameText<'_>,
    ) -> ryo_language::Symbol {
        named(symbols, text)
    }

    fn refusal_cause(&self, refusal: &PackageRefusal) -> Cause {
        refusal_cause(refusal)
    }

    fn refused_membership(&self, refusal: &PackageRefusal) -> Analysis {
        refused_membership(refusal)
    }

    fn diagnoses_in(
        &self,
        files: &[ryo_language::FilePath],
        packages: &Packages,
    ) -> Vec<Diagnosed> {
        diagnoses_in(files, packages)
    }

    fn is_unanalyzed(&self, packages: &Packages, dependency: &Dependency) -> Analysis {
        is_unanalyzed(packages, dependency)
    }

    fn unlisted_among(
        &self,
        files: &[ryo_language::FilePath],
        packages: &Packages,
    ) -> Vec<RepoPath> {
        unlisted_among(files, packages)
    }

    fn numbered(
        &self,
        files: &[ryo_language::FilePath],
        packages: &Packages,
    ) -> BTreeMap<RepoPath, ryo_language::FileId> {
        numbered(files, packages)
    }

    fn unanalyzed_cause(&self, depender: &RepoPath, target: &RepoPath) -> Cause {
        Cause::Unanalyzed {
            depender: depender.clone(),
            target: target.clone(),
        }
    }
}

impl<
    I: ryo_language::Instruments,
    P: crate::domain::paths::interface::Paths,
    W: crate::domain::workspaces::interface::Workspaces + crate::domain::workspaces::interface::Inputs,
    T: crate::domain::rust_targets::interface::DiscoverTargets,
    D: crate::domain::dependencies::interface::ReadDeclarations,
> super::interface::ReadPackages for PackageReader<I, P, W, T, D>
{
    #[cfg(test)]
    fn root_for(
        &self,
        looking: &mut Looking,
        candidate: &RepoPath,
        manifest: &Manifest,
    ) -> Result<RepoPath, PackagesError> {
        self.workspace_root(looking, candidate, manifest)
    }

    fn candidates(&self, supplied: &[ryo_language::ManifestFile]) -> Vec<RepoPath> {
        self.workspaces.candidates(supplied)
    }
    fn settled(&self, looking: &Looking) -> crate::domain::paths::types::Settlement {
        self.workspaces.settled(looking)
    }

    fn read(&self, manifests: &[RepoPath], looking: &mut Looking) -> Packages {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PackageReader.read)
            )));
        let answer = self.discover(manifests, looking);
        self.instruments.leave(start, &[]);
        answer
    }
}

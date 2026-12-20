//! The `packages` service: the manifests of a repository read as Cargo reads them, with no IO and no ports: which workspace holds
//! each package, the source file of each target, the dependencies between packages by path, and where the outputs go.
use super::constants::OUTPUTS;
use super::errors::PackagesError;
use super::interface::PackagesServicePort;
use super::types::{
    Analysis, Cause, Diagnosed, Diagnoses, PackageRefusal, Packages, Stage,
    WorkspacePackageMembership,
};
use crate::domain::dependencies::interface::ReadDeclarationsServicePort as ReadDeclarations;
use crate::domain::dependencies::types::{
    DeclaredDependencies, DeclaredDependency, Dependency, Shared,
};
use crate::domain::paths::constants::{MANIFEST, SEPARATOR};
use crate::domain::paths::interface::PathsServicePort as Paths;
use crate::domain::paths::types::{
    Placement, Relative, RepoPath, RepoPathList, RepoPathSet, Section, Settlement,
};
use crate::domain::rust_targets::interface::DiscoverTargetsServicePort as DiscoverTargets;
use crate::domain::rust_targets::types::{Inheritance, Library, Manifest};
use crate::domain::workspaces::interface::WorkspacesServicePort as Workspaces;
use crate::domain::workspaces::types::{Exclusion, Looking, Reason, WorkspaceConfiguration};
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::TableOrdinal;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use std::collections::BTreeSet;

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
fn diagnoses_in(files: &[FilePath], packages: &Packages) -> Vec<Diagnosed> {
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
                file: FileId::from(TableOrdinal::from_index(at).0),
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

/// Resolve Cargo packages with the selected worker policies.
#[derive(Debug)]
pub(super) struct PackagesService<P, W, T, D, I> {
    /// Repository path conventions.
    paths: P,
    /// Workspace membership policy.
    workspaces: W,
    /// Cargo target naming and discovery.
    targets: T,
    /// Dependency declaration reader.
    dependencies: D,
    /// Recorder selected for this project worker.
    instruments: I,
}

impl<P: Paths, W: Workspaces, T: DiscoverTargets, D: ReadDeclarations, I: Instruments>
    PackagesService<P, W, T, D, I>
{
    /// Bind the project worker to the selected policies and recorder.
    pub(super) const fn new(
        paths: P,
        workspaces: W,
        targets: T,
        dependencies: D,
        instruments: I,
    ) -> Self {
        Self {
            paths,
            workspaces,
            targets,
            dependencies,
            instruments,
        }
    }
}

impl<P: Paths, W: Workspaces, T: DiscoverTargets, D: ReadDeclarations, I: Instruments>
    PackagesServicePort for PackagesService<P, W, T, D, I>
{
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
        let mut root = Option::from(self.workspaces.root_of(looking, candidate))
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

    /// The manifests the packages name: the workspaces and their members, the packages that depend and those depended on, and the
    /// package of each directory.
    fn named_manifests(&self, packages: &Packages) -> RepoPathSet {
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
            .map(|directory| self.paths.manifest_in(directory));
        RepoPathSet(members.chain(dependencies).chain(directories).collect())
    }

    fn candidates(&self, supplied: &[ManifestFile]) -> RepoPathList {
        self.workspaces.candidates(supplied)
    }
    fn settled(&self, looking: &Looking) -> Settlement {
        self.workspaces.settled(looking)
    }

    fn read(&self, manifests: &[RepoPath], looking: &mut Looking) -> Packages {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(PackageReader.read)
        )));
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
            let membership = self
                .workspaces
                .load(looking, candidate)
                .and_then(|manifest| {
                    let root = self
                        .workspace_root(looking, candidate, &manifest)
                        .map_err(|error| Reason(error.to_string().into()))?;
                    let workspace = self
                        .workspaces
                        .members_of(looking, &root)
                        .map_err(|error| Reason(error.to_string().into()))?;
                    Ok((root, workspace))
                });
            let (root, workspace) = match membership {
                Ok(pair) => pair,
                Err(reason) => {
                    packages.refused.push(PackageRefusal {
                        manifest: candidate.clone(),
                        reason,
                    });
                    continue;
                }
            };
            let members = workspace.members;
            let root_directory = self.paths.directory_of(&root);
            let configurations = self
                .workspaces
                .configurations_above(looking, &root_directory);
            let output = configured_output(configurations).unwrap_or_else(|| {
                Option::from(
                    self.paths
                        .lexical_join(&root_directory, &Relative(OUTPUTS.into())),
                )
                .map_or(Placement::Outside, Placement::Inside)
            });
            if let Placement::Inside(path) = output {
                packages.outputs.push(path);
            }
            let shared = shared_by(&root_directory, &workspace.root);
            covered.extend(members.iter().cloned());
            for member in &members {
                let Ok(each) = self.workspaces.load(looking, member) else {
                    continue;
                };
                let Section::Present(package) = &each.package else {
                    continue;
                };
                let directory = self.paths.directory_of(member);
                let targets =
                    self.targets
                        .targets_of(&directory, &each, package, &mut looking.directories);
                let library = Option::from(self.targets.library_of(
                    &directory,
                    &each,
                    package,
                    &mut looking.directories,
                ))
                .map(|lib_root| Library {
                    root: lib_root,
                    name: self.targets.library_name(&each, package),
                });
                let dependencies = self.dependencies.declared_of(
                    &directory,
                    &each,
                    shared,
                    &mut looking.platforms,
                );
                record_member(
                    &mut packages,
                    &root,
                    member,
                    directory,
                    targets,
                    library,
                    dependencies,
                );
            }
            covered.extend([root]);
        }
        canonicalize(&mut packages);
        self.instruments.leave(start, &[]);
        packages
    }
}

/// Record resolved facts about a member without performing any further repository lookups.
fn record_member(
    packages: &mut Packages,
    root: &RepoPath,
    member: &RepoPath,
    directory: RepoPath,
    targets: RepoPathSet,
    library: Option<Library>,
    dependencies: DeclaredDependencies,
) {
    packages.roots.entry(directory).or_default().extend(targets);
    if let Some(library) = library {
        drop(packages.libraries.insert(member.clone(), library));
    }
    packages.members.push(WorkspacePackageMembership {
        workspace: root.clone(),
        package: member.clone(),
    });
    packages.dependencies.extend(
        dependencies
            .into_iter()
            .map(|dependency| dependency_of(member, dependency)),
    );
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

/// Shared declaration context for members of one Cargo workspace.
fn shared_by<'a>(directory: &'a RepoPath, manifest: &'a Manifest) -> Shared<'a> {
    Shared {
        directory,
        dependencies: match &manifest.workspace {
            Section::Present(workspace) => &workspace.dependencies,
            Section::Absent => &[],
        },
        patches: &manifest.patches,
    }
}

/// Preserve a single deterministic result for members reached through several manifests.
fn canonicalize(packages: &mut Packages) {
    packages.outputs.sort();
    packages.outputs.dedup();
    packages.members.sort();
    packages.members.dedup();
    packages.dependencies.sort();
    packages.dependencies.dedup();
    packages.refused.sort();
}

/// The nearest explicit workspace output placement, if one was configured.
fn configured_output(
    mut configurations: impl Iterator<Item = WorkspaceConfiguration>,
) -> Option<Placement> {
    configurations.find_map(|WorkspaceConfiguration { target_dir }| match target_dir {
        Section::Present(placement) => Some(placement),
        Section::Absent => None,
    })
}

impl From<&PackageRefusal> for Cause {
    fn from(refusal: &PackageRefusal) -> Self {
        refusal_cause(refusal)
    }
}

impl From<&PackageRefusal> for Analysis {
    fn from(refusal: &PackageRefusal) -> Self {
        refused_membership(refusal)
    }
}

impl From<(&Packages, &Dependency)> for Analysis {
    fn from((packages, dependency): (&Packages, &Dependency)) -> Self {
        is_unanalyzed(packages, dependency)
    }
}

impl From<(&[FilePath], &Packages)> for Diagnoses {
    fn from((files, packages): (&[FilePath], &Packages)) -> Self {
        Self(diagnoses_in(files, packages))
    }
}

impl From<(&RepoPath, &RepoPath)> for Cause {
    fn from((depender, target): (&RepoPath, &RepoPath)) -> Self {
        Self::Unanalyzed {
            depender: depender.clone(),
            target: target.clone(),
        }
    }
}

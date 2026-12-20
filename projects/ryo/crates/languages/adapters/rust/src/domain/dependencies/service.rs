//! The `dependencies` service: the dependencies of a package on packages of the repository, with no IO and no ports.
use super::constants::INHERITED;
use super::interface::{BatchServicePort, DependenciesServicePort, ReadDeclarationsServicePort};
use super::types::{
    DeclaredDependencies, DeclaredDependency, Dependency, ExternCrate, Externs, PackageLibraries,
    Shared,
};
use crate::domain::conditions::interface::ConditionsServicePort as Conditions;
use crate::domain::conditions::types::PlatformCondition;
use crate::domain::module_tree::types::ModuleSegment;
use crate::domain::paths::interface::PathsServicePort as Paths;
use crate::domain::paths::types::{Asked, Relative, RepoPath, Section};
use crate::domain::rust_targets::interface::CrateNamesServicePort as RustTargets;
use crate::domain::rust_targets::types::{
    Inheritance, Manifest, PackageName, Platform, Replacement, Revision, Version,
};
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;

/// Resolve Cargo dependencies with the selected worker policies.
#[derive(Debug)]
pub(super) struct DependenciesService<P, C, T, I> {
    /// Repository path conventions.
    paths: P,
    /// Platform condition policy for manifest declarations.
    conditions: C,
    /// Cargo target naming and discovery.
    targets: T,
    /// Recorder selected for this project worker.
    instruments: I,
}

impl<P: Paths, C: Conditions, T: RustTargets, I: Instruments> DependenciesService<P, C, T, I> {
    /// Bind the project worker to the selected policies and recorder.
    pub(super) const fn new(paths: P, conditions: C, targets: T, instruments: I) -> Self {
        Self {
            paths,
            conditions,
            targets,
            instruments,
        }
    }
}

impl<P: Paths, C: Conditions, T: RustTargets, I: Instruments> DependenciesServicePort
    for DependenciesService<P, C, T, I>
{
}

impl<P: Paths, C: Conditions, T: RustTargets, I: Instruments> ReadDeclarationsServicePort
    for DependenciesService<P, C, T, I>
{
    /// The dependencies of the manifest in `directory`, each with the manifest of its package when it names a directory of the repository.
    /// A dependency that takes the rest from the
    /// workspace names the directory the workspace gives it, from the workspace's own; one that names none names the directory the root
    /// manifest's `[patch]` or `[replace]` puts its package in, for its source.
    ///
    /// Not seen: whether the patched package's version meets the requirement, which Cargo checks when it resolves.
    fn declared_of(
        &self,
        directory: &RepoPath,
        manifest: &Manifest,
        shared: Shared<'_>,
        platforms: &mut Asked<Platform, PlatformCondition>,
    ) -> DeclaredDependencies {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DependenciesService.declared_of)
            )),
            || {
                let mut found = Vec::new();
                for each in &manifest.dependencies {
                    let (base, path, package, source, origin, requirement, checkout) =
                        if each.workspace == Inheritance::Workspace {
                            let Some(inherited) = shared
                                .dependencies
                                .iter()
                                .find(|entry| entry.key == each.key)
                                .map(|entry| (shared.directory, entry))
                            else {
                                continue;
                            };
                            (
                                inherited.0,
                                &inherited.1.path,
                                &inherited.1.package,
                                &inherited.1.source,
                                inherited.1.origin,
                                &inherited.1.version,
                                &inherited.1.checkout,
                            )
                        } else {
                            (
                                directory,
                                &each.path,
                                &each.package,
                                &each.source,
                                each.origin,
                                &each.version,
                                &each.checkout,
                            )
                        };
                    let package = match package {
                        Section::Present(name) => name.clone(),
                        Section::Absent => PackageName(each.key.0.clone()),
                    };
                    let patching = match path {
                        Section::Present(_) => None,
                        Section::Absent => shared
                            .patches
                            .iter()
                            .find(|patch| &patch.source == source && patch.package == package),
                    };
                    let target = match path {
                        Section::Present(path) => {
                            Option::from(self.paths.join(base, &Relative(path.0.clone())))
                        }
                        Section::Absent => patching.and_then(|patch| match &patch.replacement {
                            Replacement::Directory(written) => Option::from(
                                self.paths
                                    .join(shared.directory, &Relative(written.0.clone())),
                            ),
                            Replacement::Repository(_) => None,
                        }),
                    };
                    found.push(DeclaredDependency {
                        target: target
                            .as_ref()
                            .map(|target_dir| self.paths.manifest_in(target_dir)),
                        origin,
                        binding: each.key.clone(),
                        package,
                        kind: each.kind,
                        condition: match &each.platform {
                            Section::Present(platform) => {
                                Option::from(self.paths.told(platforms, platform))
                                    .unwrap_or_else(|| PlatformCondition(platform.0.clone()))
                            }
                            Section::Absent => self.conditions.unconditional(),
                        },
                        optional: each.optional,
                        requirement: requirement.clone(),
                        checkout: checkout.clone(),
                        inheritance: each.workspace,
                        replacement: patching.map_or(Section::Absent, |patch| {
                            Section::Present(patch.replacement.clone())
                        }),
                    });
                }
                DeclaredDependencies(found)
            },
        )
    }
}

/// The version requirement as the manifest writes it, empty when it writes none.
#[must_use = "discarding the returned value drops computed data"]
fn requirement_text(requirement: &Section<Version>) -> NameText<'_> {
    NameText::from(match requirement {
        Section::Present(version) => &version.0,
        Section::Absent => <&str>::default(),
    })
}

/// A revision of a git repository as the manifest writes it, empty when it writes none.
#[must_use = "discarding the returned value drops computed data"]
fn revision_text(revision: &Section<Revision>) -> NameText<'_> {
    NameText::from(match revision {
        Section::Present(revision) => &revision.0,
        Section::Absent => <&str>::default(),
    })
}

/// How the manifest spells taking the requirement from the workspace, empty when it writes its own.
#[must_use = "discarding the returned value drops computed data"]
fn catalog_text(inheritance: Inheritance) -> NameText<'static> {
    NameText::from(match inheritance {
        Inheritance::Workspace => INHERITED,
        Inheritance::Own => <&str>::default(),
    })
}

/// Where `[patch]` or `[replace]` takes a package from, as written: its directory or the URL of its git repository; empty when
/// none does.
#[must_use = "discarding the returned value drops computed data"]
fn replacement_text(replacement: &Section<Replacement>) -> NameText<'_> {
    NameText::from(match replacement {
        Section::Present(Replacement::Directory(path)) => &path.0,
        Section::Present(Replacement::Repository(url)) => &url.0,
        Section::Absent => <&str>::default(),
    })
}

/// Whether a Cargo version requirement admits one version only: one of the comparators it joins with commas is `=` with a major, a
/// minor and a patch (`=1.2.3`, `=1.2.3-rc.1`). A bare `1.2.3` is Cargo's caret, a range; `=1.2` admits every `1.2.x`.
#[must_use = "discarding the returned value drops computed data"]
fn exactness(requirement: &Section<Version>) -> Flag {
    // A whole semantic version, its pre-release and build parts aside, is three dot-separated numbers.
    let pinned = <&str>::from(requirement_text(requirement))
        .split(',')
        .any(|comparator| {
            comparator.trim().strip_prefix('=').is_some_and(|version| {
                let version = version.trim();
                let core = version.split_once('+').map_or(version, |(core, _)| core);
                let core = core.split_once('-').map_or(core, |(core, _)| core);
                let parts: Vec<&str> = core.split('.').collect();
                parts.len() == 3
                    && parts.iter().all(|part| {
                        !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())
                    })
            })
        });
    if pinned { Flag::Raised } else { Flag::Lowered }
}

impl<P: Paths, C: Conditions, T: RustTargets, I: Instruments> BatchServicePort
    for DependenciesService<P, C, T, I>
{
    fn visit_externs(&self, dependencies: &[Dependency], libraries: &PackageLibraries) -> Externs {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DependencyBatch.visit_externs)
            )),
            || {
                let mut externs = Externs::default();
                for dependency in dependencies {
                    let Some(target) = dependency
                        .target
                        .as_ref()
                        .filter(|target| **target != dependency.source)
                    else {
                        continue;
                    };
                    let Some(library) = libraries.get(target) else {
                        continue;
                    };
                    let name = if dependency.binding.0 == dependency.package.0 {
                        library.name.clone()
                    } else {
                        self.targets
                            .crate_name(&PackageName(dependency.binding.0.clone()))
                    };
                    externs
                        .by_package
                        .entry(self.paths.directory_of(&dependency.source))
                        .or_default()
                        .entry(ModuleSegment(name.0))
                        .or_default()
                        .push(ExternCrate {
                            directory: self.paths.directory_of(target),
                            root: library.root.clone(),
                            kind: dependency.kind,
                        });
                }
                externs
            },
        )
    }
}

impl<'a> From<&'a Section<Version>> for NameText<'a> {
    fn from(value: &'a Section<Version>) -> Self {
        requirement_text(value)
    }
}

impl<'a> From<&'a Section<Revision>> for NameText<'a> {
    fn from(value: &'a Section<Revision>) -> Self {
        revision_text(value)
    }
}

impl<'a> From<&'a Section<Replacement>> for NameText<'a> {
    fn from(value: &'a Section<Replacement>) -> Self {
        replacement_text(value)
    }
}

impl From<Inheritance> for NameText<'static> {
    fn from(value: Inheritance) -> Self {
        catalog_text(value)
    }
}

impl From<&Section<Version>> for Flag {
    fn from(value: &Section<Version>) -> Self {
        exactness(value)
    }
}

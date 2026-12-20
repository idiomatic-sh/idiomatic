//! Assemble manifest facts and project repository package edges and ownership.
use super::constants::{CURRENT, EMPTY, PACKAGE, PARENT, SEPARATOR, UNRESOLVED_CATALOG};
use super::interface::{
    CombineDeclarationsServicePort, ManifestPathsServicePort, PackageLocationsServicePort,
    PackagesServicePort, RelativePathsServicePort,
};
use super::types::AssembledPackages;
use super::types::PackageFacts;
use super::types::{
    Containment, Dependency, Diagnosed, Directory, ManifestKind, ManifestPath, Package,
    PackageName, PackageProjection, PackageSet, PackageView, ReadAs, RepositoryPath, Requirement,
    Stage, Version,
};
use ryo_language::DependencyKind;
use ryo_language::DependencyOrigin;
use ryo_language::FileId;
use ryo_language::FilePackageRow;
use ryo_language::Instruments;
use ryo_language::Optionality;
use ryo_language::PointName;
use ryo_language::WorkspaceMemberRow;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::concepts::manifest::types::Refused;

/// Assemble declarations using the policy selected by the project.
#[derive(Clone, Debug)]
pub(super) struct PackagesService<I, D> {
    /// Measuring kit supplied by the project.
    instruments: I,
    /// Rules for combining facts from multiple manifests.
    declarations: D,
}

impl<I: Instruments, D> PackagesService<I, D> {
    /// Bind the project dependencies once.
    pub(super) const fn new(instruments: I, declarations: D) -> Self {
        Self {
            instruments,
            declarations,
        }
    }
}

/// Override spec replacing `name` for `package`, read from the workspace root or standalone manifest.
fn replacement_of(packages: &PackageSet, package: &Package, name: &PackageName) -> Version {
    let member = packages
        .entries
        .iter()
        .any(|each| each.declared.members.contains(&package.manifest));
    packages
        .entries
        .iter()
        .filter(|each| {
            (each.manifest == package.manifest && !member)
                || each.declared.members.contains(&package.manifest)
        })
        .find_map(|each| each.declared.overrides.get(name))
        .cloned()
        .unwrap_or_else(|| Version(Box::default()))
}

/// Directory containing the file, empty for files at the repository root.
fn directory(path: RepositoryPath<'_>) -> Directory<'_> {
    Directory(
        path.0
            .rsplit_once(SEPARATOR)
            .map_or(EMPTY, |(directory, _)| directory),
    )
}

/// Check directory boundaries so a sibling with a shared prefix stays outside.
fn within(directory: Directory<'_>, path: RepositoryPath<'_>) -> Containment {
    if directory.0.is_empty()
        || path
            .0
            .strip_prefix(directory.0)
            .is_some_and(|rest| rest.starts_with(SEPARATOR))
    {
        Containment::Inside
    } else {
        Containment::Outside
    }
}

/// Distinguish a package manifest from a configuration file.
fn is_package(path: RepositoryPath<'_>) -> ManifestKind {
    if path.0.rsplit(SEPARATOR).next() == Some(PACKAGE) {
        ManifestKind::Package
    } else {
        ManifestKind::Configuration
    }
}

impl<I, D> PackageLocationsServicePort for PackagesService<I, D> {
    fn directory<'a>(&self, path: RepositoryPath<'a>) -> Directory<'a> {
        directory(path)
    }

    fn within(&self, directory: Directory<'_>, path: RepositoryPath<'_>) -> Containment {
        within(directory, path)
    }
}

impl<I, D> RelativePathsServicePort for PackagesService<I, D> {
    fn relative(&self, base: Directory<'_>, path: RepositoryPath<'_>) -> ManifestPath {
        if path.0.starts_with(SEPARATOR) {
            return ManifestPath(path.0.into());
        }
        let mut parts = base
            .0
            .split(SEPARATOR)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>();
        for part in path.0.split(SEPARATOR) {
            match part {
                EMPTY | CURRENT => {}
                PARENT => {
                    if parts.last().is_some_and(|last| *last != PARENT) {
                        let _: Option<&str> = parts.pop();
                    } else {
                        parts.push(PARENT);
                    }
                }
                part => parts.push(part),
            }
        }
        ManifestPath(parts.join(&SEPARATOR.to_string()).into())
    }
}

impl<I, D> ManifestPathsServicePort for PackagesService<I, D> {
    fn is_package(&self, path: RepositoryPath<'_>) -> ManifestKind {
        is_package(path)
    }
}

/// Find the closest enclosing package by directory length.
fn owner<'a>(packages: &'a PackageSet, path: RepositoryPath<'_>) -> Option<&'a Package> {
    packages
        .entries
        .iter()
        .filter(|package| {
            is_package(RepositoryPath(&package.manifest.0)) == ManifestKind::Package
                && within(directory(RepositoryPath(&package.manifest.0)), path)
                    == Containment::Inside
        })
        .max_by_key(|package| directory(RepositoryPath(&package.manifest.0)).0.len())
}

/// Find the file number assigned to a listed manifest.
fn file(files: &[FilePath], path: &ManifestPath) -> Option<FileId> {
    let place = files.iter().position(|file| file.as_ref() == &*path.0)?;
    match u32::try_from(place) {
        Ok(number) => Some(FileId::from(number)),
        Err(_) => None,
    }
}

impl From<PackageView<'_>> for Vec<Diagnosed> {
    fn from(view: PackageView<'_>) -> Self {
        let PackageView { packages, files } = view;
        packages
            .refused
            .iter()
            .filter_map(|refused| {
                let raw_path = refused.path.as_ref();
                file(files, &ManifestPath(raw_path.into())).map(|at| Diagnosed {
                    file: at,
                    read_as: ReadAs(raw_path.rsplit(SEPARATOR).next().unwrap_or_default().into()),
                    stage: if refused.reason.as_ref().starts_with(UNRESOLVED_CATALOG) {
                        Stage::Validation
                    } else {
                        Stage::Parse
                    },
                    reason: refused.reason.clone(),
                })
            })
            .collect()
    }
}

impl From<PackageView<'_>> for PackageProjection<Dependency> {
    fn from(view: PackageView<'_>) -> Self {
        let PackageView { packages, files } = view;
        let mut rows = Vec::new();
        let mut refused = packages.refused.clone();
        for package in &packages.entries {
            if is_package(RepositoryPath(&package.manifest.0)) == ManifestKind::Package {
                for requirement in package
                    .declared
                    .requirements
                    .iter()
                    .filter(|requirement| requirement.catalog.is_none())
                {
                    let Some(source) = file(files, &package.manifest) else {
                        continue;
                    };
                    let replacement = replacement_of(packages, package, &requirement.package);
                    let found = packages.entries.iter().find(|candidate| {
                        is_package(RepositoryPath(&candidate.manifest.0)) == ManifestKind::Package
                            && requirement.target.as_ref().map_or_else(
                                || candidate.declared.name.as_ref() == Some(&requirement.package),
                                |path| path == &candidate.manifest,
                            )
                    });
                    let Some(target) = found else {
                        rows.push(Dependency {
                            source,
                            target: FileId::NO_FILE,
                            requirement: requirement.clone(),
                            replacement,
                        });
                        continue;
                    };
                    if let Some(target_id) = file(files, &target.manifest) {
                        let mut requirement = requirement.clone();
                        if let Some(name) = &target.declared.name {
                            requirement.package = name.clone();
                        }
                        rows.push(Dependency {
                            source,
                            target: target_id,
                            requirement,
                            replacement,
                        });
                    }
                }
            }
            for reference in &package.declared.references {
                if let (Some(source), Some(target)) = (
                    owner(packages, RepositoryPath(&package.manifest.0)),
                    owner(packages, RepositoryPath(&reference.0)),
                ) && source.manifest != target.manifest
                    && let (Some(source_id), Some(target_id)) =
                        (file(files, &source.manifest), file(files, &target.manifest))
                {
                    let Some(name) = &target.declared.name else {
                        refused.push(Refused {
                            path: FilePath::from(package.manifest.0.to_string()),
                            reason: ToolMessage::from(format!(
                                "the project reference `{}` is into `{}`, a package with no name: the dependency on it has no package name to be a row",
                                reference.0, target.manifest.0
                            )),
                        });
                        continue;
                    };
                    let row = Dependency {
                        source: source_id,
                        target: target_id,
                        requirement: Requirement {
                            binding: name.clone(),
                            package: name.clone(),
                            target: None,
                            kind: DependencyKind::Normal,
                            optional: Optionality::Required,
                            origin: DependencyOrigin::Path,
                            catalog: None,
                            spec: Version(Box::default()),
                            written_catalog: Version(Box::default()),
                        },
                        replacement: Version(Box::default()),
                    };
                    if !rows.contains(&row) {
                        rows.push(row);
                    }
                }
            }
        }
        PackageProjection { rows, refused }
    }
}

impl From<PackageView<'_>> for Vec<WorkspaceMemberRow> {
    fn from(view: PackageView<'_>) -> Self {
        let PackageView { packages, files } = view;
        packages
            .entries
            .iter()
            .flat_map(|package| {
                package.declared.members.iter().filter_map(|member| {
                    if !packages
                        .entries
                        .iter()
                        .any(|entry| &entry.manifest == member)
                    {
                        return None;
                    }
                    Some(WorkspaceMemberRow {
                        workspace: file(files, &package.manifest)?,
                        package: file(files, member)?,
                    })
                })
            })
            .collect()
    }
}

impl From<PackageView<'_>> for Vec<FilePackageRow> {
    fn from(view: PackageView<'_>) -> Self {
        let PackageView { packages, files } = view;
        files
            .iter()
            .enumerate()
            .filter_map(|(index, path)| {
                let package = owner(packages, RepositoryPath(path.as_ref()))?;
                let Ok(number) = u32::try_from(index) else {
                    return None;
                };
                Some(FilePackageRow {
                    path: FileId::from(number),
                    package: file(files, &package.manifest)?,
                })
            })
            .collect()
    }
}

impl<I: Instruments, D: CombineDeclarationsServicePort> PackagesServicePort
    for PackagesService<I, D>
{
    type Instruments = I;
    type Declarations = D;

    fn assembled(&self, facts: PackageFacts) -> AssembledPackages {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            // Preserve the recorded point across the service migration.
            stringify!(PackageAssembler.assembled)
        )));
        let (own, foreign): (Vec<_>, Vec<_>) = facts
            .into_iter()
            .partition(|fact| fact.manifest == fact.about);
        let mut packages: Vec<Package> = Vec::new();
        for fact in own.into_iter().chain(foreign) {
            match packages
                .iter_mut()
                .find(|package| package.manifest == fact.about)
            {
                Some(package) => {
                    package.declared = self
                        .declarations
                        .combined(std::mem::take(&mut package.declared), fact.declared);
                }
                None if fact.manifest == fact.about => packages.push(Package {
                    manifest: fact.about,
                    declared: fact.declared,
                }),
                None => {}
            }
        }
        self.instruments.leave(start, &[]);
        AssembledPackages(packages)
    }
}

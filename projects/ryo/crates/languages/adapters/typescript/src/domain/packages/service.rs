//! Implementation of `Packages`: pure repository package edges and nearest-package file ownership.

use super::constants::{CURRENT, EMPTY, PACKAGE, PARENT, SEPARATOR, UNRESOLVED_CATALOG};
use super::interface::{
    AssemblePackages, CombineDeclarations, ManifestSymbols, PackageLocations, Packages,
};
use super::types::PackageAssembler;
use super::types::{
    Containment, Declared, Dependency, Diagnosed, Directory, Fact, ManifestKind, ManifestPath,
    Package, PackageName, PackageProjection, PackageSet, ReadAs, RepositoryPath, Requirement,
    Stage, Version,
};
use ryo_language::{
    ByteSlice, DependencyKind, DependencyOrigin, FileId, FilePackageRow, FilePath, NO_FILE,
    NameText, Optionality, Refused, Symbol, SymbolTable, Symbols, ToolMessage, WorkspaceMemberRow,
};

/// Worker-bound operations implementing `Packages`.
#[derive(Clone, Debug)]
pub(crate) struct PackagesService<I, T, D> {
    /// Recorder selected for this worker.
    instruments: I,
    /// Intern manifest spellings in the project's dictionary.
    symbols: T,
    /// Merge policy selected by the root.
    declarations: D,
}

impl<I: ryo_language::Instruments, T: ManifestSymbols, D: CombineDeclarations>
    PackagesService<I, T, D>
{
    /// Bind the worker and its collaborators once at provider composition.
    pub(crate) const fn new(instruments: I, symbols: T, declarations: D) -> Self {
        Self {
            instruments,
            symbols,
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

impl<I: ryo_language::Instruments, T: ManifestSymbols, D: CombineDeclarations> PackageLocations
    for PackagesService<I, T, D>
{
    fn directory<'a>(&self, path: RepositoryPath<'a>) -> Directory<'a> {
        Directory(
            path.0
                .rsplit_once(SEPARATOR)
                .map_or(EMPTY, |(directory, _)| directory),
        )
    }

    fn within(&self, directory: Directory<'_>, path: RepositoryPath<'_>) -> Containment {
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
}

impl<I: ryo_language::Instruments, T: ManifestSymbols, D: CombineDeclarations + Clone> Packages
    for PackagesService<I, T, D>
{
    fn symbols(&self) -> &impl ManifestSymbols {
        &self.symbols
    }

    type Assembler = PackageAssembler<I, D>;
    fn assembler(&self) -> Self::Assembler {
        PackageAssembler {
            instruments: self.instruments.clone(),
            declarations: self.declarations.clone(),
        }
    }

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

    fn is_package(&self, path: RepositoryPath<'_>) -> ManifestKind {
        if path.0.rsplit(SEPARATOR).next() == Some(PACKAGE) {
            ManifestKind::Package
        } else {
            ManifestKind::Configuration
        }
    }

    fn owner<'a>(&self, packages: &'a PackageSet, path: RepositoryPath<'_>) -> Option<&'a Package> {
        packages
            .entries
            .iter()
            .filter(|package| {
                self.is_package(RepositoryPath(&package.manifest.0)) == ManifestKind::Package
                    && self.within(self.directory(RepositoryPath(&package.manifest.0)), path)
                        == Containment::Inside
            })
            .max_by_key(|package| self.directory(RepositoryPath(&package.manifest.0)).0.len())
    }

    fn file(&self, files: &[FilePath], path: &ManifestPath) -> Option<FileId> {
        let place = files.iter().position(|file| file.as_ref() == &*path.0)?;
        match u32::try_from(place) {
            Ok(number) => Some(FileId::from(number)),
            Err(_) => None,
        }
    }

    fn diagnoses_in(&self, files: &[FilePath], packages: &PackageSet) -> Vec<Diagnosed> {
        packages
            .refused
            .iter()
            .filter_map(|refused| {
                let raw_path = refused.path.as_ref();
                self.file(files, &ManifestPath(raw_path.into()))
                    .map(|at| Diagnosed {
                        file: at,
                        read_as: ReadAs(
                            raw_path.rsplit(SEPARATOR).next().unwrap_or_default().into(),
                        ),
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

    fn dependencies(
        &self,
        files: &[FilePath],
        packages: &PackageSet,
    ) -> PackageProjection<Dependency> {
        let mut rows = Vec::new();
        let mut refused = packages.refused.clone();
        for package in &packages.entries {
            if self.is_package(RepositoryPath(&package.manifest.0)) == ManifestKind::Package {
                for requirement in package
                    .declared
                    .requirements
                    .iter()
                    .filter(|requirement| requirement.catalog.is_none())
                {
                    let Some(source) = self.file(files, &package.manifest) else {
                        continue;
                    };
                    let replacement = replacement_of(packages, package, &requirement.package);
                    let found = packages.entries.iter().find(|candidate| {
                        self.is_package(RepositoryPath(&candidate.manifest.0))
                            == ManifestKind::Package
                            && requirement.target.as_ref().map_or_else(
                                || candidate.declared.name.as_ref() == Some(&requirement.package),
                                |path| path == &candidate.manifest,
                            )
                    });
                    let Some(target) = found else {
                        rows.push(Dependency {
                            source,
                            target: NO_FILE,
                            requirement: requirement.clone(),
                            replacement,
                        });
                        continue;
                    };
                    if let Some(target_id) = self.file(files, &target.manifest) {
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
                    self.owner(packages, RepositoryPath(&package.manifest.0)),
                    self.owner(packages, RepositoryPath(&reference.0)),
                ) && source.manifest != target.manifest
                    && let (Some(source_id), Some(target_id)) = (
                        self.file(files, &source.manifest),
                        self.file(files, &target.manifest),
                    )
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

    fn members(&self, files: &[FilePath], packages: &PackageSet) -> Vec<WorkspaceMemberRow> {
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
                        workspace: self.file(files, &package.manifest)?,
                        package: self.file(files, member)?,
                    })
                })
            })
            .collect()
    }

    fn ownership(&self, files: &[FilePath], packages: &PackageSet) -> Vec<FilePackageRow> {
        files
            .iter()
            .enumerate()
            .filter_map(|(index, path)| {
                let package = self.owner(packages, RepositoryPath(path.as_ref()))?;
                let Ok(number) = u32::try_from(index) else {
                    return None;
                };
                Some(FilePackageRow {
                    path: FileId::from(number),
                    package: self.file(files, &package.manifest)?,
                })
            })
            .collect()
    }

    fn named(&self, symbols: &mut Symbols, name: &PackageName) -> Symbol {
        self.symbols
            .intern(symbols, NameText::from(name.0.as_ref()))
    }

    fn projected<Row>(&self, packages: &PackageSet, rows: Vec<Row>) -> PackageProjection<Row> {
        PackageProjection {
            rows,
            refused: packages.refused.clone(),
        }
    }
}

/// Combine entries from a primary manifest and its supplemental configuration.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MergeDeclarations;

impl CombineDeclarations for MergeDeclarations {
    fn combined(&self, mut left: Declared, right: Declared) -> Declared {
        left.name = left.name.or(right.name);
        left.members.extend(right.members);
        left.members.sort();
        left.members.dedup();
        left.requirements.extend(right.requirements);
        left.references.extend(right.references);
        left.catalogs.default.0.extend(right.catalogs.default.0);
        left.catalogs.named.extend(right.catalogs.named);
        left.base_url = left.base_url.or(right.base_url);
        left.aliases.extend(right.aliases);
        left.extends.extend(right.extends);
        left.overrides.extend(right.overrides);
        left
    }
}

impl<I: ryo_language::Instruments, P: CombineDeclarations> AssemblePackages
    for PackageAssembler<I, P>
{
    type Declarations = P;
    fn declarations(&self) -> &P {
        &self.declarations
    }
    fn assembled(&self, facts: Vec<Fact>) -> Vec<Package> {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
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
                        .declarations()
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
        packages
    }
}

impl<T: SymbolTable> ManifestSymbols for T {
    fn intern(&self, symbols: &mut Symbols, text: NameText<'_>) -> Symbol {
        self.intern_derived(symbols, ByteSlice::from(&[][..]), text)
    }
}

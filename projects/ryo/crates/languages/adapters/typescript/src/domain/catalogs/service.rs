//! Implementation of `Catalogs`: dependency specs, catalogs, and `catalog:` resolution.

use super::constants::{
    ALIAS_PREFIX, ANYWHERE, CATALOG_PREFIX, DEFAULT, FILE_MANIFEST, FILE_PREFIX, GIT_PREFIXES,
    GIT_SUFFIX, LINK_PREFIX, PATH_STARTS, SEMVER_PREFIX, URL_PREFIXES, WORKSPACE_PREFIX,
};
use super::interface::{CatalogProjection, Catalogs, ReadRequirements, ResolveCatalogs};
use super::types::{CatalogResolver, RequirementReader};
use crate::domain::packages::constants::{SEPARATOR, UNRESOLVED_CATALOG};
use crate::domain::packages::interface::{PackageLocations, Packages};
use crate::domain::packages::types::{
    Binding, Catalog, CatalogName, CatalogTable, Containment, Directory, ManifestPath, PackageName,
    PackageSet, RepositoryPath, Requirement, Spec, Version,
};
use ryo_language::{
    DependencyKind, DependencyOrigin, FilePath, Flag, Optionality, Refused, ToolMessage,
};
use std::collections::BTreeMap;

/// Worker-bound operations implementing `Catalogs`.
#[derive(Clone, Debug)]
pub(crate) struct CatalogsService<I, P, R> {
    /// Workspace catalog resolution with the same kit and path policies.
    resolver: CatalogResolver<I, P, R>,
}

impl<I: ryo_language::Instruments, P: PackageLocations, R: ReadRequirements>
    CatalogsService<I, P, R>
{
    /// Bind the worker and its collaborators once at provider composition.
    pub(crate) const fn new(instruments: I, packages: P, requirements: R) -> Self {
        Self {
            resolver: CatalogResolver {
                requirements,
                instruments,
                packages,
            },
        }
    }
}

/// Directory named by `spec` (`file:`, `link:`, `./`, `../`).
fn directory_of(spec: Spec<'_>) -> Option<RepositoryPath<'_>> {
    let text = spec.0.trim();
    text.strip_prefix(FILE_PREFIX)
        .or_else(|| text.strip_prefix(LINK_PREFIX))
        .or_else(|| {
            PATH_STARTS
                .iter()
                .any(|start| text.starts_with(start))
                .then_some(text)
        })
        .map(RepositoryPath)
}

/// Infers `DependencyOrigin` from `spec`.
fn origin_of(spec: Spec<'_>) -> DependencyOrigin {
    let text = spec.0.trim();
    if text.starts_with(WORKSPACE_PREFIX) {
        DependencyOrigin::Workspace
    } else if directory_of(spec).is_some() {
        DependencyOrigin::Path
    } else if GIT_PREFIXES.iter().any(|prefix| text.starts_with(prefix)) {
        DependencyOrigin::Git
    } else if URL_PREFIXES.iter().any(|prefix| text.starts_with(prefix)) {
        if text.split('#').next().unwrap_or(text).ends_with(GIT_SUFFIX) {
            DependencyOrigin::Git
        } else {
            DependencyOrigin::Url
        }
    } else if !text.starts_with(ALIAS_PREFIX)
        && !text.starts_with('@')
        && text.split('#').next().is_some_and(|repository| {
            repository.split('/').count() == 2 && !repository.contains(' ')
        })
    {
        DependencyOrigin::Git
    } else {
        DependencyOrigin::Registry
    }
}

/// Looks up `binding` in default or named catalog `name`.
fn spec_of<'a>(
    catalogs: &'a CatalogTable,
    name: &CatalogName,
    binding: &PackageName,
) -> Option<&'a Version> {
    let named = |catalog: &CatalogName| catalogs.named.get(catalog)?.0.get(binding);
    if name.0.is_empty() || &*name.0 == DEFAULT {
        catalogs
            .default
            .0
            .get(binding)
            .or_else(|| named(&CatalogName(DEFAULT.into())))
    } else {
        named(name)
    }
}

impl<I: ryo_language::Instruments, P: PackageLocations, R: ReadRequirements> Catalogs
    for CatalogsService<I, P, R>
{
    type Requirements = R;
    fn requirements(&self) -> &Self::Requirements {
        &self.resolver.requirements
    }

    type Resolver = CatalogResolver<I, P, R>;
    fn into_resolver(self) -> Self::Resolver {
        self.resolver
    }

    fn overridden(&self, key: Binding<'_>) -> Option<PackageName> {
        let name = key.0.strip_prefix(ANYWHERE).unwrap_or(key.0);
        let rest = match name.strip_prefix('@') {
            Some(scoped) => match scoped.split_once('/') {
                Some((scope, rest)) if !scope.is_empty() => rest,
                Some(_) | None => return None,
            },
            None => name,
        };
        let plain = !rest.is_empty() && !rest.contains(['@', '/', '>', '*', ' ']);
        plain.then(|| PackageName(name.into()))
    }

    fn catalog<Name, Range>(&self, entries: BTreeMap<Name, Range>) -> Catalog
    where
        Name: Into<Box<str>>,
        Range: Into<Box<str>>,
    {
        Catalog(
            entries
                .into_iter()
                .map(|(name, range)| (PackageName(name.into()), Version(range.into())))
                .collect(),
        )
    }
}

impl<P: Packages> ReadRequirements for RequirementReader<P> {
    fn requirement(
        &self,
        base: Directory<'_>,
        binding: Binding<'_>,
        spec: Spec<'_>,
        kind: DependencyKind,
        optional: Optionality,
    ) -> Requirement {
        if let Some(name) = spec.0.strip_prefix(CATALOG_PREFIX) {
            return Requirement {
                binding: PackageName(binding.0.into()),
                package: PackageName(binding.0.into()),
                target: None,
                kind,
                optional,
                origin: DependencyOrigin::Registry,
                catalog: Some(CatalogName(name.trim().into())),
                spec: Version(spec.0.into()),
                written_catalog: Version(spec.0.into()),
            };
        }
        let name = spec
            .0
            .strip_prefix(ALIAS_PREFIX)
            .map_or(binding.0, |alias| {
                alias
                    .rsplit_once('@')
                    .filter(|(name, _)| !name.is_empty())
                    .map_or(alias, |(name, _)| name)
            });
        Requirement {
            binding: PackageName(binding.0.into()),
            package: PackageName(name.into()),
            origin: origin_of(spec),
            target: directory_of(spec).map(|path| {
                self.packages.relative(
                    base,
                    RepositoryPath(&format!(
                        "{}{SEPARATOR}{FILE_MANIFEST}",
                        path.0.trim_end_matches(SEPARATOR)
                    )),
                )
            }),
            kind,
            optional,
            catalog: None,
            spec: Version(spec.0.into()),
            written_catalog: Version(Box::default()),
        }
    }
}
impl<I: ryo_language::Instruments, P: PackageLocations, R: ReadRequirements> ResolveCatalogs
    for CatalogResolver<I, P, R>
{
    fn resolved(&self, packages: &mut PackageSet) -> Vec<Refused> {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(CatalogResolver.resolved)
            )));
        let roots: Vec<(ManifestPath, CatalogTable)> = packages
            .entries
            .iter()
            .filter(|package| package.declared.catalogs != CatalogTable::default())
            .map(|package| (package.manifest.clone(), package.declared.catalogs.clone()))
            .collect();
        let mut refused = Vec::new();
        for package in &mut packages.entries {
            let manifest = package.manifest.clone();
            let nearest = roots
                .iter()
                .filter(|(root, _)| {
                    self.packages.within(
                        self.packages.directory(RepositoryPath(&root.0)),
                        RepositoryPath(&manifest.0),
                    ) == Containment::Inside
                })
                .max_by_key(|(root, _)| self.packages.directory(RepositoryPath(&root.0)).0.len());
            for requirement in &mut package.declared.requirements {
                let Some(name) = requirement.catalog.clone() else {
                    continue;
                };
                let version = nearest.and_then(|(root, each)| {
                    spec_of(each, &name, &requirement.binding).map(|found| (root, found))
                });
                if let Some((root, version)) = version {
                    let written = requirement.written_catalog.clone();
                    *requirement = self.requirements.requirement(
                        self.packages.directory(RepositoryPath(&root.0)),
                        Binding(&requirement.binding.0),
                        Spec(&version.0),
                        requirement.kind,
                        requirement.optional,
                    );
                    requirement.written_catalog = written;
                } else {
                    refused.push(Refused {
                        path: FilePath::from(manifest.0.to_string()),
                        reason: ToolMessage::from(format!(
                            "{UNRESOLVED_CATALOG}{}` has an entry for `{}`: its version is unknown",
                            if name.0.is_empty() { DEFAULT } else { &name.0 },
                            requirement.binding.0
                        )),
                    });
                }
            }
        }
        self.instruments.leave(start, &[]);
        refused
    }
}

impl<I: ryo_language::Instruments, P: PackageLocations, R: ReadRequirements> CatalogProjection
    for CatalogsService<I, P, R>
{
    fn exactness(&self, spec: &Version) -> Flag {
        let text = spec.0.trim();
        let version = text
            .strip_prefix(WORKSPACE_PREFIX)
            .or_else(|| {
                text.strip_prefix(ALIAS_PREFIX).map(|alias| {
                    alias
                        .rsplit_once('@')
                        .filter(|(name, _)| !name.is_empty())
                        .map_or(<&str>::default(), |(_, version)| version)
                })
            })
            .unwrap_or(text)
            .trim();
        let version = version.strip_prefix('=').unwrap_or(version).trim_start();
        let version = version.strip_prefix('v').unwrap_or(version);
        let core = version.split_once('+').map_or(version, |(core, _)| core);
        let core = core.split_once('-').map_or(core, |(core, _)| core);
        let parts: Vec<&str> = core.split('.').collect();
        let whole = parts.len() == 3
            && parts
                .iter()
                .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
            && !version.contains(char::is_whitespace);
        if whole { Flag::Raised } else { Flag::Lowered }
    }
    fn revision_of<'a>(&self, spec: &'a Version, origin: DependencyOrigin) -> Spec<'a> {
        if origin != DependencyOrigin::Git {
            return Spec(<&str>::default());
        }
        Spec(
            spec.0
                .split_once('#')
                .map(|(_, fragment)| fragment.trim())
                .filter(|fragment| !fragment.starts_with(SEMVER_PREFIX))
                .unwrap_or_default(),
        )
    }
}

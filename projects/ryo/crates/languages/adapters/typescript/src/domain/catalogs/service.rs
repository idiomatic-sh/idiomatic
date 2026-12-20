//! Catalog entries, overrides and resolution.
use super::interface::{CatalogEntriesServicePort, CatalogsServicePort};
use super::types::CatalogEntries;
use super::types::CatalogRefusals;
use super::types::OverriddenPackage;
use crate::domain::packages::constants::UNRESOLVED_CATALOG;
use crate::domain::packages::interface::PackageLocationsServicePort;
use crate::domain::packages::types::{
    Binding, Catalog, CatalogName, CatalogTable, Containment, ManifestPath, PackageName,
    PackageSet, RepositoryPath, Requirement, Spec, Version,
};
use crate::domain::requirements::constants::{
    ALIAS_PREFIX, ANYWHERE, DEFAULT, SEMVER_PREFIX, WORKSPACE_PREFIX,
};
use crate::domain::requirements::interface::RequirementsServicePort;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::concepts::manifest::types::Refused;
use ryo_language::{DependencyOrigin, Flag, Instruments, PointName};

/// The selected project policies for catalogs.
#[derive(Clone)]
pub(super) struct CatalogsService<I, P, R> {
    /// Observer attached to this worker.
    instruments: I,
    /// Selected package path rules.
    packages: P,
    /// Version requirement policy.
    requirements: R,
}
impl<I, P, R> CatalogsService<I, P, R>
where
    I: Instruments,
{
    /// Retain the root selections.
    pub(super) const fn new(instruments: I, packages: P, requirements: R) -> Self {
        Self {
            instruments,
            packages,
            requirements,
        }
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

impl<'a> From<&'a Requirement> for Spec<'a> {
    fn from(requirement: &'a Requirement) -> Self {
        let spec = &requirement.spec;
        let origin = requirement.origin;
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
impl From<&Version> for Flag {
    fn from(spec: &Version) -> Self {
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
}

impl<I, P, R> CatalogEntriesServicePort for CatalogsService<I, P, R> {
    fn overridden(&self, key: Binding<'_>) -> OverriddenPackage {
        let name = key.0.strip_prefix(ANYWHERE).unwrap_or(key.0);
        let rest = match name.strip_prefix('@') {
            Some(scoped) => match scoped.split_once('/') {
                Some((scope, rest)) if !scope.is_empty() => rest,
                Some(_) | None => return OverriddenPackage::Other,
            },
            None => name,
        };
        let plain = !rest.is_empty() && !rest.contains(['@', '/', '>', '*', ' ']);
        plain.then(|| PackageName(name.into())).into()
    }

    fn catalog<Name, Range>(&self, entries: CatalogEntries<Name, Range>) -> Catalog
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

impl<I: Instruments, P: PackageLocationsServicePort, R: RequirementsServicePort> CatalogsServicePort
    for CatalogsService<I, P, R>
{
    fn resolved(&self, packages: &mut PackageSet) -> CatalogRefusals {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(CatalogsService.resolved)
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
        CatalogRefusals(refused)
    }
}

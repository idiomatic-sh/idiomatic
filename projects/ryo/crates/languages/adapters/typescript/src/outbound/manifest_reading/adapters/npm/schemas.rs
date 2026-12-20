//! The package manifest's shape as npm and Yarn write it, with the overrides pnpm writes in it, and its conversion to a package
//! declaration.
use super::adapter::ManifestReadingNpmAdapter;
use crate::domain::catalogs::interface::CatalogEntriesServicePort;
use crate::domain::packages::interface::ManifestPathsServicePort;
use crate::domain::packages::types::{
    Binding, Declared, Directory, ManifestKind, ManifestPath, PackageName, RepositoryPath, Spec,
    Version,
};
use crate::domain::requirements::interface::RequirementsServicePort;
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use globset::GlobBuilder;
use ryo_language::DependencyKind;
use ryo_language::Optionality;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// A string value read from a `package.json` manifest.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
struct NpmTextSchema(String);

/// A dependency, override, or peer-meta key read from a `package.json` manifest.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
struct NpmKeySchema(String);

/// A boolean flag read from a `package.json` manifest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
struct NpmFlagSchema(bool);

/// `workspaces`: the member globs, as a list or under `packages`.
#[derive(Deserialize)]
#[serde(untagged)]
enum NpmWorkspacesSchema {
    /// The member globs, written as a list.
    List(Vec<NpmTextSchema>),
    /// The object form Yarn also accepts.
    Object {
        /// The member globs.
        #[serde(default)]
        packages: Vec<NpmTextSchema>,
    },
}

/// The parts of a package manifest a declaration is read from.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NpmPackageSchema {
    /// The package's name.
    name: Option<NpmTextSchema>,
    /// The workspace's members.
    workspaces: Option<NpmWorkspacesSchema>,
    /// The packages it needs to run, by name and spec.
    #[serde(default)]
    dependencies: BTreeMap<NpmKeySchema, NpmTextSchema>,
    /// The packages it needs to be developed.
    #[serde(default)]
    dev_dependencies: BTreeMap<NpmKeySchema, NpmTextSchema>,
    /// The packages it expects the dependent to provide.
    #[serde(default)]
    peer_dependencies: BTreeMap<NpmKeySchema, NpmTextSchema>,
    /// The packages it runs without when they fail to install.
    #[serde(default)]
    optional_dependencies: BTreeMap<NpmKeySchema, NpmTextSchema>,
    /// What it says of each peer dependency: whether it is optional.
    #[serde(default)]
    peer_dependencies_meta: BTreeMap<NpmKeySchema, PeerMetaSchema>,
    /// npm's overrides: a spec for a package, or an object whose `.` is the spec for the package and whose other keys are for what
    /// it depends on.
    #[serde(default)]
    overrides: BTreeMap<NpmKeySchema, OverrideSchema>,
    /// Yarn's resolutions, which Bun reads too: a spec for each package.
    #[serde(default)]
    resolutions: BTreeMap<NpmKeySchema, NpmTextSchema>,
    /// pnpm's settings in the manifest, read for its overrides.
    pnpm: Option<PnpmSchema>,
}

/// One of npm's overrides.
#[derive(Deserialize)]
#[serde(untagged)]
enum OverrideSchema {
    /// The spec that replaces the package.
    Spec(NpmTextSchema),
    /// The spec for the package under `.`, and the overrides of what it depends on, which are not about the package.
    Nested {
        /// The spec for the package, when there is one.
        #[serde(rename = ".")]
        own: Option<NpmTextSchema>,
    },
}

/// The `pnpm` settings of a manifest.
#[derive(Default, Deserialize)]
struct PnpmSchema {
    /// A spec for each package.
    #[serde(default)]
    overrides: BTreeMap<NpmKeySchema, NpmTextSchema>,
}

/// What `peerDependenciesMeta` says of one peer dependency.
#[derive(Default, Deserialize)]
struct PeerMetaSchema {
    /// Whether the dependent works without the peer.
    #[serde(default)]
    optional: NpmFlagSchema,
}

impl From<NpmTextSchema> for PackageName {
    fn from(name: NpmTextSchema) -> Self {
        Self(name.0.into())
    }
}

impl<I, P: ManifestPathsServicePort, C: CatalogEntriesServicePort, R: RequirementsServicePort>
    ManifestReadingNpmAdapter<I, P, C, R>
{
    /// The specs the manifest puts in the place of every dependency on a package, by its name: npm's `overrides`, then Yarn's
    /// `resolutions`, then pnpm's `overrides`, the first that names a package kept. A key that selects only some of a package's
    /// dependents is no override of a dependency's own.
    fn overrides_of(
        &self,
        overrides: BTreeMap<NpmKeySchema, OverrideSchema>,
        resolutions: BTreeMap<NpmKeySchema, NpmTextSchema>,
        pnpm: Option<PnpmSchema>,
    ) -> BTreeMap<PackageName, Version> {
        let mut found = BTreeMap::new();
        let written = overrides
            .into_iter()
            .filter_map(|(key, each)| match each {
                OverrideSchema::Spec(spec) => Some((key, spec)),
                OverrideSchema::Nested { own } => own.map(|spec| (key, spec)),
            })
            .chain(resolutions)
            .chain(pnpm.into_iter().flat_map(|settings| settings.overrides));
        for (key, spec) in written {
            if let crate::domain::catalogs::types::OverriddenPackage::Named(name) =
                self.catalogs.overridden(Binding(&key.0))
            {
                let _: &mut Version = found.entry(name).or_insert(Version(spec.0.into()));
            }
        }
        found
    }

    /// Selects workspace member manifests matching `workspaces` globs from `candidates`.
    fn workspace_members(
        &self,
        base: Directory<'_>,
        manifest_path: &FilePath,
        candidates: &[FilePath],
        workspaces: Option<NpmWorkspacesSchema>,
    ) -> Result<Vec<ManifestPath>, ManifestReadingError> {
        let mut members = BTreeSet::new();
        let patterns = match workspaces {
            Some(
                NpmWorkspacesSchema::List(patterns)
                | NpmWorkspacesSchema::Object { packages: patterns },
            ) => patterns,
            None => Vec::new(),
        };
        let mut includes = Vec::new();
        let mut excludes = Vec::new();
        for pattern in patterns {
            let (negated, pattern) = pattern
                .0
                .strip_prefix('!')
                .map_or((false, pattern.0.as_str()), |pattern| (true, pattern));
            let pattern = self.packages.relative(base, RepositoryPath(pattern));
            let matcher = GlobBuilder::new(&pattern.0)
                .literal_separator(true)
                .build()
                .map_err(|error| ManifestReadingError::Unreadable(error.to_string().into()))?
                .compile_matcher();
            if negated {
                excludes.push(matcher);
            } else {
                includes.push(matcher);
            }
        }
        for candidate in candidates {
            let candidate_path = candidate.as_ref();
            if candidate != manifest_path
                && self.packages.is_package(RepositoryPath(candidate_path)) == ManifestKind::Package
                && includes.iter().any(|pattern| {
                    pattern.is_match(self.packages.directory(RepositoryPath(candidate_path)).0)
                })
                && !excludes.iter().any(|pattern| {
                    pattern.is_match(self.packages.directory(RepositoryPath(candidate_path)).0)
                })
            {
                let _: bool = members.insert(ManifestPath(candidate_path.into()));
            }
        }
        Ok(members.into_iter().collect())
    }

    /// Decode a manifest and apply the provider's package rules.
    pub(super) fn read(
        &self,
        manifest: &ManifestFile,
        candidates: &[FilePath],
    ) -> Result<Declared, ManifestReadingError> {
        let text = manifest.text.as_ref();
        let package: NpmPackageSchema = serde_json::from_str(text)
            .map_err(|error| ManifestReadingError::Unreadable(error.to_string().into()))?;
        let base = self
            .packages
            .directory(RepositoryPath(manifest.path.as_ref()));
        let members =
            self.workspace_members(base, &manifest.path, candidates, package.workspaces)?;
        let mut requirements = Vec::new();
        for (table, kind, optional) in [
            (
                &package.dependencies,
                DependencyKind::Normal,
                Optionality::Required,
            ),
            (
                &package.dev_dependencies,
                DependencyKind::Dev,
                Optionality::Required,
            ),
            (
                &package.peer_dependencies,
                DependencyKind::Peer,
                Optionality::Required,
            ),
            (
                &package.optional_dependencies,
                DependencyKind::Normal,
                Optionality::Optional,
            ),
        ] {
            for (binding, version) in table {
                if kind == DependencyKind::Normal
                    && optional == Optionality::Required
                    && package.optional_dependencies.contains_key(binding)
                {
                    continue;
                }
                let optional = if kind == DependencyKind::Peer
                    && package
                        .peer_dependencies_meta
                        .get(binding)
                        .is_some_and(|meta| meta.optional.0)
                {
                    Optionality::Optional
                } else {
                    optional
                };
                requirements.push(self.requirements.requirement(
                    base,
                    Binding(&binding.0),
                    Spec(&version.0),
                    kind,
                    optional,
                ));
            }
        }
        let overrides = self.overrides_of(package.overrides, package.resolutions, package.pnpm);
        Ok(Declared {
            name: package.name.map(PackageName::from),
            members,
            requirements,
            overrides,
            ..Declared::default()
        })
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

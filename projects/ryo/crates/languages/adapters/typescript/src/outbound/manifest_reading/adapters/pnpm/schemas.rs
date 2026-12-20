//! The typed shape of `pnpm-workspace.yaml` and its conversion to package declarations.
use super::adapter::ManifestReadingPnpmAdapter;
use crate::domain::catalogs::interface::CatalogEntriesServicePort;
use crate::domain::packages::interface::ManifestPathsServicePort;
use crate::domain::packages::types::{
    Binding, CatalogName, CatalogTable, Declared, ManifestKind, ManifestPath, RepositoryPath,
    Version,
};
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use globset::GlobBuilder;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use serde::Deserialize;
use std::collections::BTreeMap;

/// A string value read from `pnpm-workspace.yaml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
struct PnpmTextSchema(String);

impl From<PnpmTextSchema> for Box<str> {
    fn from(value: PnpmTextSchema) -> Self {
        value.0.into_boxed_str()
    }
}

/// A catalog or override key read from `pnpm-workspace.yaml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
struct PnpmKeySchema(String);

impl From<PnpmKeySchema> for Box<str> {
    fn from(value: PnpmKeySchema) -> Self {
        value.0.into_boxed_str()
    }
}

/// What a pnpm workspace file declares: member globs, a default catalog and named catalogs.
#[derive(Default, Deserialize)]
struct PnpmWorkspaceSchema {
    /// The globs of the workspace's member packages.
    #[serde(default)]
    packages: Vec<PnpmTextSchema>,
    /// The default catalog.
    #[serde(default)]
    catalog: BTreeMap<PnpmKeySchema, PnpmTextSchema>,
    /// The named catalogs.
    #[serde(default)]
    catalogs: BTreeMap<PnpmKeySchema, BTreeMap<PnpmKeySchema, PnpmTextSchema>>,
    /// A spec for each package, which replaces every dependency on it.
    #[serde(default)]
    overrides: BTreeMap<PnpmKeySchema, PnpmTextSchema>,
}

impl<I, P: ManifestPathsServicePort, C: CatalogEntriesServicePort>
    ManifestReadingPnpmAdapter<I, P, C>
{
    /// Decode a manifest and apply the provider's package rules.
    pub(super) fn read(
        &self,
        manifest: &ManifestFile,
        candidates: &[FilePath],
    ) -> Result<Declared, ManifestReadingError> {
        // An empty YAML document declares nothing.
        let Some(workspace) =
            yaml_serde::from_str::<Option<PnpmWorkspaceSchema>>(manifest.text.as_ref())
                .map_err(|error| ManifestReadingError::Unreadable(error.to_string().into()))?
        else {
            return Ok(Declared::default());
        };
        let base = self
            .packages
            .directory(RepositoryPath(manifest.path.as_ref()));
        let mut includes = Vec::new();
        let mut excludes = Vec::new();
        for pattern in workspace.packages {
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
        let mut members = Vec::new();
        for candidate in candidates {
            let candidate_path = candidate.as_ref();
            let candidate_directory = self.packages.directory(RepositoryPath(candidate_path)).0;
            if self.packages.is_package(RepositoryPath(candidate_path)) == ManifestKind::Package
                && includes
                    .iter()
                    .any(|pattern| pattern.is_match(candidate_directory))
                && !excludes
                    .iter()
                    .any(|pattern| pattern.is_match(candidate_directory))
            {
                members.push(ManifestPath(candidate_path.into()));
            }
        }
        members.sort();
        members.dedup();
        // A key that selects only some of a package's dependents is no override of a dependency's own.
        let overrides = workspace
            .overrides
            .into_iter()
            .filter_map(|(key, spec)| {
                Option::from(self.catalogs.overridden(Binding(&key.0)))
                    .map(|name| (name, Version(spec.0.into())))
            })
            .collect();
        Ok(Declared {
            members,
            overrides,
            catalogs: CatalogTable {
                default: self.catalogs.catalog(workspace.catalog.into()),
                named: workspace
                    .catalogs
                    .into_iter()
                    .map(|(name, entries)| {
                        (
                            CatalogName(name.into()),
                            self.catalogs.catalog(entries.into()),
                        )
                    })
                    .collect(),
            },
            ..Declared::default()
        })
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

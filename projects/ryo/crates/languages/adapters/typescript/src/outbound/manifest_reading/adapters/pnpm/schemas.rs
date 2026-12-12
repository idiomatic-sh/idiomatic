//! The typed shape of `pnpm-workspace.yaml` and its conversion to package declarations.

use crate::domain::catalogs::interface::Catalogs as _;
use crate::domain::catalogs::service::CatalogsService;
use crate::domain::packages::interface::Packages as _;
use crate::domain::packages::service::PackagesService;
use crate::domain::packages::types::{
    Binding, CatalogName, CatalogTable, Declared, ManifestKind, ManifestPath, RepositoryPath,
    Version,
};
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use ryo_language::{FilePath, ManifestFile};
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

/// The workspace file to read and the files its globs may match.
pub(super) struct PnpmManifestSchema<'a> {
    /// The workspace file's path and text.
    pub manifest: &'a ManifestFile,
    /// The repository's files, which the member globs select from.
    pub candidates: &'a [FilePath],
}

impl TryFrom<PnpmManifestSchema<'_>> for Declared {
    type Error = ManifestReadingError;

    fn try_from(input: PnpmManifestSchema<'_>) -> Result<Self, Self::Error> {
        let base = PackagesService.directory(RepositoryPath(input.manifest.path.as_ref()));
        // An empty file is a null document, which declares nothing.
        let Some(workspace) =
            yaml_serde::from_str::<Option<PnpmWorkspaceSchema>>(input.manifest.text.as_ref())
                .map_err(|error| ManifestReadingError::Unreadable(error.to_string().into()))?
        else {
            return Ok(Declared::default());
        };
        let mut includes = Vec::new();
        let mut excludes = Vec::new();
        for pattern in workspace.packages {
            let (negated, pattern) = pattern
                .0
                .strip_prefix('!')
                .map_or((false, pattern.0.as_str()), |pattern| (true, pattern));
            let pattern = PackagesService.relative(base, RepositoryPath(pattern));
            let matcher = globset::GlobBuilder::new(&pattern.0)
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
        for candidate in input.candidates {
            let candidate_path = candidate.as_ref();
            let candidate_directory = PackagesService.directory(RepositoryPath(candidate_path)).0;
            if PackagesService.is_package(RepositoryPath(candidate_path)) == ManifestKind::Package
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
                CatalogsService
                    .overridden(Binding(&key.0))
                    .map(|name| (name, Version(spec.0.into())))
            })
            .collect();
        Ok(Declared {
            members,
            overrides,
            catalogs: CatalogTable {
                default: CatalogsService.catalog(workspace.catalog),
                named: workspace
                    .catalogs
                    .into_iter()
                    .map(|(name, entries)| {
                        (CatalogName(name.into()), CatalogsService.catalog(entries))
                    })
                    .collect(),
            },
            ..Declared::default()
        })
    }
}

/// Read the external workspace manifest into the domain's declaration.
pub(super) fn read(
    manifest: &ManifestFile,
    candidates: &[FilePath],
) -> Result<Declared, ManifestReadingError> {
    Declared::try_from(PnpmManifestSchema {
        manifest,
        candidates,
    })
}

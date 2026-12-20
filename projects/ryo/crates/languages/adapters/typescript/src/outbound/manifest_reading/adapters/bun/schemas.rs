//! The catalogs Bun writes in the root package manifest: at the top level, or beside the workspace packages.
use super::adapter::ManifestReadingBunAdapter;
use crate::domain::catalogs::interface::CatalogEntriesServicePort;
use crate::domain::packages::types::{CatalogName, CatalogTable, Declared};
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use serde::Deserialize;
use serde::de::IgnoredAny;
use std::collections::BTreeMap;

/// A string value read from a Bun catalog entry.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
struct BunTextSchema(String);

impl From<BunTextSchema> for Box<str> {
    fn from(value: BunTextSchema) -> Self {
        value.0.into_boxed_str()
    }
}

/// A package or catalog key read from a Bun manifest.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
struct BunKeySchema(String);

impl From<BunKeySchema> for Box<str> {
    fn from(value: BunKeySchema) -> Self {
        value.0.into_boxed_str()
    }
}

/// `workspaces`: the member globs alone, or an object that may carry catalogs beside them.
#[derive(Deserialize)]
#[serde(untagged)]
enum BunWorkspacesSchema {
    /// The member globs, which this adapter leaves to npm's.
    List(Vec<IgnoredAny>),
    /// The object form, whose catalogs Bun reads.
    Object {
        /// The default catalog written beside the members.
        #[serde(default)]
        catalog: BTreeMap<BunKeySchema, BunTextSchema>,
        /// The named catalogs written beside the members.
        #[serde(default)]
        catalogs: BTreeMap<BunKeySchema, BTreeMap<BunKeySchema, BunTextSchema>>,
    },
}

/// The parts of a root package manifest that hold Bun's catalogs.
#[derive(Default, Deserialize)]
struct BunPackageSchema {
    /// The workspace, which may hold the catalogs.
    workspaces: Option<BunWorkspacesSchema>,
    /// The default catalog written at the top level.
    #[serde(default)]
    catalog: BTreeMap<BunKeySchema, BunTextSchema>,
    /// The named catalogs written at the top level.
    #[serde(default)]
    catalogs: BTreeMap<BunKeySchema, BTreeMap<BunKeySchema, BunTextSchema>>,
}

impl<I, C: CatalogEntriesServicePort> ManifestReadingBunAdapter<I, C> {
    /// Decode a manifest and apply the provider's package rules.
    pub(super) fn read(&self, manifest: &ManifestFile) -> Result<Declared, ManifestReadingError> {
        let package: BunPackageSchema = serde_json::from_str(manifest.text.as_ref())
            .map_err(|error| ManifestReadingError::Unreadable(error.to_string().into()))?;
        let mut default = package.catalog;
        let mut named = package.catalogs;
        match package.workspaces {
            Some(BunWorkspacesSchema::Object {
                catalog: beside_default,
                catalogs: beside_named,
            }) => {
                default.extend(beside_default);
                named.extend(beside_named);
            }
            // A workspace list holds no catalog; its patterns belong to the npm adapter.
            Some(BunWorkspacesSchema::List(patterns)) => drop(patterns),
            None => {}
        }
        Ok(Declared {
            catalogs: CatalogTable {
                default: self.catalogs.catalog(default.into()),
                named: named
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

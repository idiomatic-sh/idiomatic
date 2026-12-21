//! The fake of the `manifest` port: one product, held in memory.

use crate::outbound::manifest::errors::ManifestError;
use crate::outbound::manifest::interface::ManifestPort;
use crate::outbound::manifest::types::{HookTable, ManifestText, Products};
use asymptote_values::domain::manifest::types::{
    Argument, Argv, Fix, Group, Hook, HookName, Manifest, Output, ProductRoot, Seconds, Tool,
};
use asymptote_values::domain::violations::types::ToolId;

/// What the core's tests stand in for `manifest` with.
#[derive(Debug, Default)]
pub struct ManifestFake {
    /// The product's root.
    pub root: ProductRoot,
    /// Its tools.
    pub manifest: Manifest,
    /// What was written, as `root`'s manifest.
    pub written: std::sync::Mutex<Vec<(ProductRoot, Manifest)>>,
}

impl ManifestFake {
    /// A product at `root` whose tools are `ids`, each read as SARIF and in the `lint` group.
    #[must_use]
    pub fn of(root: &str, ids: &[&str]) -> Self {
        Self {
            root: ProductRoot(root.into()),
            manifest: Manifest {
                asymptote: asymptote_values::domain::manifest::types::Pin::Unpinned,
                jobs: asymptote_values::domain::manifest::types::JobLimit::Serial,
                tools: ids
                    .iter()
                    .map(|id| Tool {
                        target: asymptote_values::domain::manifest::types::Target::Always,
                        id: ToolId((*id).into()),
                        run: Argv(vec![Argument((*id).into())]),
                        fix: Fix::Absent,
                        output: Output::Sarif,
                        groups: vec![Group("lint".into())],
                        timeout: Seconds(60),
                        tolerance: std::collections::BTreeMap::new(),
                        direction: std::collections::BTreeMap::new(),
                        isolation: asymptote_values::domain::manifest::types::Isolation::Shared,
                    })
                    .collect(),
                members: Vec::new(),
                hooks: vec![Hook {
                    name: HookName("pre-commit".into()),
                    groups: vec![Group("lint".into())],
                }],
            },
            written: std::sync::Mutex::default(),
        }
    }
}

impl ManifestPort for ManifestFake {
    fn find(&self, start: &ProductRoot) -> Result<ProductRoot, ManifestError> {
        if start.0.starts_with(&*self.root.0) {
            Ok(self.root.clone())
        } else {
            Err(ManifestError::Missing {
                start: start.0.to_string(),
            })
        }
    }

    fn read(&self, _root: &ProductRoot) -> Result<Manifest, ManifestError> {
        Ok(self.manifest.clone())
    }

    fn parse(&self, text: &ManifestText) -> Result<Manifest, ManifestError> {
        let table: toml::Table = toml::from_str(&text.0).map_err(|error| ManifestError::Shape {
            path: "<in-memory>".into(),
            reason: error.to_string(),
        })?;
        let mut parsed = self.manifest.clone();
        if let Some(entries) = table.get("members").and_then(toml::Value::as_array) {
            parsed.members = entries
                .iter()
                .filter_map(toml::Value::as_str)
                .map(|item| asymptote_values::domain::manifest::types::Member(item.into()))
                .collect();
        }
        Ok(parsed)
    }

    fn members(&self, _root: &ProductRoot) -> Result<Products, ManifestError> {
        Ok(Products::default())
    }

    fn topmost(&self, start: &ProductRoot) -> Result<ProductRoot, ManifestError> {
        self.find(start)
    }

    fn hooks(&self, start: &ProductRoot) -> Result<HookTable, ManifestError> {
        self.find(start)
            .map(|_| HookTable(self.manifest.hooks.clone()))
    }

    fn create(&self, root: &ProductRoot, manifest: &Manifest) -> Result<(), ManifestError> {
        self.written
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((root.clone(), manifest.clone()));
        Ok(())
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;

//! The `uv` adapter of the manifest reading port: the `[tool.uv.workspace]` and `[tool.uv.sources]` tables of a `pyproject.toml`
//! read into the port's own types. The library's names stop here.

use ryo_language::{FilePath, ManifestFile, ManifestName};

use super::constants::MANIFESTS;
use super::schemas::declared;
use crate::domain::packages::types::ManifestPath;
use crate::domain::packages::types::MetadataDemand;
use crate::domain::patterns::constants::SEPARATOR;
use crate::outbound::manifest_reading::interface::ManifestReadingPort;
use crate::outbound::manifest_reading::types::Claim;
use crate::outbound::manifest_reading::types::ManifestRead;

/// The `uv` manifest reading adapter.
#[derive(Debug)]
pub(crate) struct ManifestReadingUvAdapter;

impl ManifestReadingPort for ManifestReadingUvAdapter {
    fn manifests(&self) -> &'static [ManifestName] {
        MANIFESTS
    }

    fn claims(&self, path: &FilePath) -> Claim {
        let base = path.as_ref().rsplit(SEPARATOR).next();
        if self
            .manifests()
            .iter()
            .any(|name| base == Some(<&str>::from(*name)))
        {
            Claim::Reads
        } else {
            Claim::Skips
        }
    }

    fn read(&self, manifest: &ManifestFile, demand: MetadataDemand) -> ManifestRead {
        if demand == MetadataDemand::Diagnostics {
            return ManifestRead {
                declaration: None,
                validation: None,
                consulted: Vec::new(),
            };
        }
        ManifestRead {
            declaration: Some(declared(
                &ManifestPath(manifest.path.as_ref().into()),
                ryo_language::NameText::from(manifest.text.as_ref()),
            )),
            validation: None,
            consulted: Vec::new(),
        }
    }
}

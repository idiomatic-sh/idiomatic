//! The fake of the `manifest_reading` port: what the language's tests stand in for it with.
use super::super::errors::ManifestReadingError;
use super::super::interface::ManifestReadingOutboundPort;
use super::super::types::Claim;
use crate::domain::packages::types::{Declared, MetadataDemand, Naming, PackageName};
use crate::outbound::manifest_reading::types::ManifestRead;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::ManifestName;
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::concepts::manifest::types::ManifestFile;

const FAKE_MANIFESTS: &[ManifestName] = &[ManifestName::literal(b"pyproject.toml")];

/// What the language's tests stand in for `project` with: it claims `pyproject.toml`, a manifest declares a package named by its text,
/// and text that opens a table it does not close, an unreadable manifest, is refused.
pub(crate) struct ManifestReadingFake;

impl ManifestReadingOutboundPort for ManifestReadingFake {
    fn manifests(&self) -> &'static [ManifestName] {
        FAKE_MANIFESTS
    }

    fn claims(&self, path: &FilePath) -> Claim {
        if path.as_ref().rsplit('/').next() == Some("pyproject.toml") {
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
            declaration: Some((|| {
                let text = &manifest.text;
                if text.as_ref().starts_with("[project\n") {
                    return Err(ManifestReadingError::Unreadable {
                        reason: ToolMessage::from("the fake was told to fail".to_owned()),
                    });
                }
                let name = text
                    .as_ref()
                    .strip_prefix("[project]\nname = \"")
                    .and_then(|rest| rest.split('"').next())
                    .map_or(Naming::Unnamed, |name| {
                        Naming::Named(PackageName(name.into()))
                    });
                Ok(Declared {
                    name,
                    members: Vec::new(),
                    excludes: Vec::new(),
                    requirements: Vec::new(),
                    sources: Vec::new(),
                    overrides: Vec::new(),
                })
            })()),
            validation: None,
            consulted: Vec::new(),
        }
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;

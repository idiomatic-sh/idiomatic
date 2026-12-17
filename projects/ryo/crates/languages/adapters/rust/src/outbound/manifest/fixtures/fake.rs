//! A deterministic stand-in for the shared adapter contract.
use super::super::errors::ManifestError;
use super::super::interface::ManifestOutboundPort;
use crate::domain::paths::types::{FileText, Section};
use crate::domain::rust_targets::types::{
    Config, Manifest, PackageName, PackageSection, WrittenPath,
};
use crate::domain::workspaces::types::Reason;

/// Accept a one-field package or build configuration and refuse unknown documents.
pub(crate) struct ManifestFake;
impl ManifestOutboundPort for ManifestFake {
    fn read(&self, text: &FileText) -> Result<Manifest, ManifestError> {
        let name = text
            .0
            .trim()
            .strip_prefix("[package]\nname = \"")
            .and_then(|value| value.strip_suffix('"'))
            .filter(|name| !name.is_empty() && !name.contains(['\n', '"']))
            .ok_or_else(|| ManifestError::Unreadable {
                reason: Reason("expected a named package".into()),
            })?;
        Ok(Manifest {
            package: Section::Present(PackageSection {
                name: PackageName(name.into()),
                ..PackageSection::default()
            }),
            ..Manifest::default()
        })
    }
    fn configuration(&self, text: &FileText) -> Result<Config, ManifestError> {
        let target_dir = if text.0.trim().is_empty() {
            Section::Absent
        } else {
            let path = text
                .0
                .trim()
                .strip_prefix("[build]\ntarget-dir = \"")
                .and_then(|value| value.strip_suffix('"'))
                .filter(|value| !value.is_empty() && !value.contains(['\n', '"']))
                .ok_or_else(|| ManifestError::Unreadable {
                    reason: Reason("expected a build directory".into()),
                })?;
            Section::Present(WrittenPath(path.into()))
        };
        Ok(Config { target_dir })
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;

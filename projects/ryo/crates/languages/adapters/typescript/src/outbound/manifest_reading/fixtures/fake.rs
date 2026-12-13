//! A manifest reading port fake with the empty and refused contract cases.

use super::super::{errors::ManifestReadingError, interface::ManifestReadingOutboundPort};
use crate::domain::packages::types::{Declared, ManifestPath};
use crate::outbound::manifest_reading::types::ManifestRequest;
use ryo_language::{ManifestFile, ManifestName};

/// Manifest claimed by `ManifestReadingFake`.
const CLAIMS: &[ManifestName] = &[ManifestName::literal(b"package.json")];

/// A manifest reading adapter that declares nothing for `{}` and refuses any other text.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ManifestReadingFake;

impl ManifestReadingOutboundPort for ManifestReadingFake {
    fn claims(&self) -> &'static [ManifestName] {
        CLAIMS
    }

    fn about(&self, manifest: &ManifestFile) -> ManifestPath {
        ManifestPath(manifest.path.as_ref().into())
    }

    fn declared(&self, request: ManifestRequest<'_>) -> Result<Declared, ManifestReadingError> {
        if request.manifest.text.as_ref() == "{}" {
            Ok(Declared::default())
        } else {
            Err(ManifestReadingError::Unreadable(
                ryo_language::ToolMessage::from("fixture refusal".to_owned()),
            ))
        }
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;

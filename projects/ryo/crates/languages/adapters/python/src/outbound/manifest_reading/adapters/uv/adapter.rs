//! The `uv` adapter of the manifest reading port: the `[tool.uv.workspace]` and `[tool.uv.sources]` tables of a `pyproject.toml`
//! read into the port's own types. The library's names stop here.
use super::constants::MANIFESTS;
use crate::domain::packages::interface::PackagesServicePort;
use crate::domain::packages::types::{ManifestPath, MetadataDemand};
use crate::domain::patterns::constants::SEPARATOR;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;
use crate::outbound::manifest_reading::types::{Claim, ManifestRead};
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::ManifestName;
use ryo_language::connection::concepts::manifest::types::ManifestFile;

/// The `uv` manifest reading adapter.
#[derive(Debug)]
pub(super) struct ManifestReadingUvAdapter<I, P> {
    /// Resolve workspace-relative references.
    pub(super) packages: P,
    /// Kit selected by the project root.
    instruments: I,
}

impl<I, P> ManifestReadingUvAdapter<I, P> {
    /// Bind this reader once for the project.
    pub(super) const fn new(packages: P, instruments: I) -> Self {
        Self {
            packages,
            instruments,
        }
    }
}

impl<I: Instruments, P: PackagesServicePort + Send + Sync> ManifestReadingOutboundPort
    for ManifestReadingUvAdapter<I, P>
{
    fn manifests(&self) -> &'static [ManifestName] {
        MANIFESTS
    }

    fn claims(&self, path: &FilePath) -> Claim {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ManifestReadingUvAdapter.claims)
            )),
            || {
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
            },
        )
    }

    fn read(&self, manifest: &ManifestFile, demand: MetadataDemand) -> ManifestRead {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ManifestReadingUvAdapter.read)
            )),
            || {
                if demand == MetadataDemand::Diagnostics {
                    return ManifestRead {
                        declaration: None,
                        validation: None,
                        consulted: Vec::new(),
                    };
                }
                ManifestRead {
                    declaration: Some(self.declared(
                        &ManifestPath(manifest.path.as_ref().into()),
                        NameText::from(manifest.text.as_ref()),
                    )),
                    validation: None,
                    consulted: Vec::new(),
                }
            },
        )
    }
}

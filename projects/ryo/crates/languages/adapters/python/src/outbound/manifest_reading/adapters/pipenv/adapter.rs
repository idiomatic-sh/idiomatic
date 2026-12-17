//! The `pipenv` adapter of the manifest reading port: the `[packages]` and `[dev-packages]` tables of a `Pipfile` read into the port's own
//! types. The library's names stop here.
use super::constants::MANIFESTS;
use crate::domain::dependencies::interface::DependenciesServicePort;
use crate::domain::packages::interface::PackagesServicePort;
use crate::domain::packages::types::{ManifestPath, MetadataDemand};
use crate::domain::patterns::constants::SEPARATOR;
use crate::outbound::manifest_reading::interface::{ManifestReadingOutboundPort, RequirementPorts};
use crate::outbound::manifest_reading::types::{Claim, ManifestRead};
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::ManifestName;
use ryo_language::connection::concepts::manifest::types::ManifestFile;

/// The `pipenv` manifest reading adapter.
#[derive(Debug)]
pub(super) struct ManifestReadingPipenvAdapter<I, P, D> {
    /// Policies shared with project resolution.
    pub(super) requirements: RequirementPorts<P, D>,
    /// Kit selected by the project root.
    instruments: I,
}

impl<I, P, D> ManifestReadingPipenvAdapter<I, P, D> {
    /// Bind this reader once for the project.
    pub(super) const fn new(requirements: RequirementPorts<P, D>, instruments: I) -> Self {
        Self {
            requirements,
            instruments,
        }
    }
}

impl<I: Instruments, P: PackagesServicePort + Send + Sync, D: DependenciesServicePort + Send + Sync>
    ManifestReadingOutboundPort for ManifestReadingPipenvAdapter<I, P, D>
{
    fn manifests(&self) -> &'static [ManifestName] {
        MANIFESTS
    }

    fn claims(&self, path: &FilePath) -> Claim {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ManifestReadingPipenvAdapter.claims)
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
                stringify!(ManifestReadingPipenvAdapter.read)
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

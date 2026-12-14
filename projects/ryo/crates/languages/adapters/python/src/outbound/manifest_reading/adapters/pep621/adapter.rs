//! The `pep621` adapter of the manifest reading port: the `[project]`, `[dependency-groups]` and `[build-system]` tables of a `pyproject.toml`
//! read into the port's own types. The library's names stop here.

use crate::domain::dependencies::interface::DependenciesServicePort;
use crate::domain::packages::interface::PackagesServicePort;
use crate::outbound::manifest_reading::types::RequirementPorts;
use ryo_language::{FilePath, ManifestFile, ManifestName};

use super::constants::MANIFESTS;
use crate::domain::packages::types::MetadataDemand;
use crate::domain::patterns::constants::SEPARATOR;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;
use crate::outbound::manifest_reading::types::Claim;
use crate::outbound::manifest_reading::types::ManifestRead;

/// The `pep621` manifest reading adapter.
#[derive(Debug)]
pub(super) struct ManifestReadingPep621Adapter<I, P, D> {
    /// Policies shared with project resolution.
    pub(super) requirements: RequirementPorts<P, D>,
    /// Kit selected by the project root.
    instruments: I,
}

impl<I, P, D> ManifestReadingPep621Adapter<I, P, D> {
    /// Bind this reader once for the project.
    pub(super) const fn new(requirements: RequirementPorts<P, D>, instruments: I) -> Self {
        Self {
            requirements,
            instruments,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    P: PackagesServicePort + Send + Sync,
    D: DependenciesServicePort + Send + Sync,
> ManifestReadingOutboundPort for ManifestReadingPep621Adapter<I, P, D>
{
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
        self.instruments.measure(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ManifestReadingPep621Adapter.read)
            )),
            || self.decode(ryo_language::NameText::from(manifest.text.as_ref()), demand),
        )
    }
}

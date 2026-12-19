//! The `pip` adapter of the manifest reading port: a requirements file read into the port's own types. The names of the files it asks the
//! repository for are the ones every project shares; the shapes `requirements-*.txt` and `requirements/*.txt` it claims when the
//! repository hands them over.
use super::constants::{DIRECTORY, NAMES, PREFIX, SUFFIX};
use crate::domain::dependencies::interface::DependenciesServicePort;
use crate::domain::packages::interface::PackagesServicePort;
use crate::domain::packages::types::{ManifestPath, MetadataDemand};
use crate::domain::patterns::constants::SEPARATOR;
use crate::outbound::manifest_reading::interface::{ManifestReadingOutboundPort, RequirementPorts};
use crate::outbound::manifest_reading::types::{AvailableManifests, Claim, ManifestRead};
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::ManifestName;
use ryo_language::connection::concepts::manifest::types::ManifestFile;

/// The `pip` manifest reading adapter, over every manifest of the run's repository: the files a requirements file includes are read from them.
#[derive(Debug)]
pub(super) struct ManifestReadingPipAdapter<I, P, D> {
    /// Policies shared with project resolution.
    pub(super) requirements: RequirementPorts<P, D>,
    /// Kit selected by the project root.
    instruments: I,
    /// Manifests available for included requirements.
    pub(super) available: Vec<ManifestFile>,
}

impl<I, P, D> ManifestReadingPipAdapter<I, P, D> {
    /// Bind this reader once for the project.
    pub(super) fn new(
        requirements: RequirementPorts<P, D>,
        instruments: I,
        available: AvailableManifests,
    ) -> Self {
        Self {
            requirements,
            instruments,
            available: available.0,
        }
    }
}

impl<I: Instruments, P: PackagesServicePort + Send + Sync, D: DependenciesServicePort + Send + Sync>
    ManifestReadingOutboundPort for ManifestReadingPipAdapter<I, P, D>
{
    fn manifests(&self) -> &'static [ManifestName] {
        NAMES
    }

    fn claims(&self, path: &FilePath) -> Claim {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ManifestReadingPipAdapter.claims)
            )),
            || {
                let mut parts = path.as_ref().rsplit(SEPARATOR);
                let name = parts.next().unwrap_or_default();
                let in_directory = parts.next() == Some(DIRECTORY);
                let by_name = NAMES.iter().any(|each| <&str>::from(*each) == name)
                    || (name.starts_with(PREFIX) && name.ends_with(SUFFIX));
                if by_name || (in_directory && name.ends_with(SUFFIX)) {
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
                stringify!(ManifestReadingPipAdapter.read)
            )),
            || {
                let mut reading = self.read_manifest(
                    &ManifestPath(manifest.path.as_ref().into()),
                    NameText::from(manifest.text.as_ref()),
                );
                if demand == MetadataDemand::Diagnostics {
                    reading.declaration = None;
                }
                reading
            },
        )
    }
}

//! The `pip` adapter of the manifest reading port: a requirements file read into the port's own types. The names of the files it asks the
//! repository for are the ones every project shares; the shapes `requirements-*.txt` and `requirements/*.txt` it claims when the
//! repository hands them over.

use crate::domain::dependencies::interface::DependenciesServicePort;
use crate::domain::packages::interface::PackagesServicePort;
use ryo_language::{FilePath, ManifestFile, ManifestName};

use super::constants::{DIRECTORY, NAMES, PREFIX, SUFFIX};
use crate::domain::packages::types::ManifestPath;
use crate::domain::packages::types::MetadataDemand;
use crate::domain::patterns::constants::SEPARATOR;
use crate::outbound::manifest_reading::interface::ManifestReadingPort;
use crate::outbound::manifest_reading::types::Claim;
use crate::outbound::manifest_reading::types::ManifestRead;

/// The `pip` manifest reading adapter, over every manifest of the run's repository: the files a requirements file includes are read from them.
#[derive(Debug)]
pub(crate) struct ManifestReadingPipAdapter<I, P, D> {
    /// Resolve package names and local references.
    pub(crate) packages: P,
    /// Interpret version constraints and checkout references.
    pub(crate) dependencies: D,
    /// Kit chosen by the provider composition root.
    pub(crate) instruments: I,
    /// Every manifest of the repository.
    pub(super) available: Vec<ManifestFile>,
}

impl<I, P, D> ManifestReadingPipAdapter<I, P, D> {
    /// The adapter over every manifest of the run's repository.
    #[must_use = "returns a value that should be used by the caller"]
    pub(crate) fn new(
        packages: P,
        dependencies: D,
        instruments: I,
        available: Vec<ManifestFile>,
    ) -> Self {
        Self {
            packages,
            dependencies,
            instruments,
            available,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    P: PackagesServicePort + Send + Sync,
    D: DependenciesServicePort + Send + Sync,
> ManifestReadingPort for ManifestReadingPipAdapter<I, P, D>
{
    fn manifests(&self) -> &'static [ManifestName] {
        NAMES
    }

    fn claims(&self, path: &FilePath) -> Claim {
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
    }

    fn read(&self, manifest: &ManifestFile, demand: MetadataDemand) -> ManifestRead {
        self.instruments.measure(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ManifestReadingPipAdapter.read)
            )),
            || {
                let mut reading = self.read_manifest(
                    &ManifestPath(manifest.path.as_ref().into()),
                    ryo_language::NameText::from(manifest.text.as_ref()),
                );
                if demand == MetadataDemand::Diagnostics {
                    reading.declaration = None;
                }
                reading
            },
        )
    }
}

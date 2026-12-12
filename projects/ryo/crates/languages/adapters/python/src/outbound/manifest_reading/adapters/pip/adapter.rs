//! The `pip` adapter of the manifest reading port: a requirements file read into the port's own types. The names of the files it asks the
//! repository for are the ones every project shares; the shapes `requirements-*.txt` and `requirements/*.txt` it claims when the
//! repository hands them over.

use ryo_language::{FilePath, ManifestFile, ManifestName};

use super::constants::{DIRECTORY, NAMES, PREFIX, SUFFIX};
use super::schemas::read_manifest;
use crate::domain::packages::types::ManifestPath;
use crate::domain::packages::types::MetadataDemand;
use crate::domain::patterns::constants::SEPARATOR;
use crate::outbound::manifest_reading::interface::ManifestReadingPort;
use crate::outbound::manifest_reading::types::Claim;
use crate::outbound::manifest_reading::types::ManifestRead;

/// The `pip` manifest reading adapter, over every manifest of the run's repository: the files a requirements file includes are read from them.
#[derive(Debug)]
pub(crate) struct ManifestReadingPipAdapter<I> {
    /// Kit chosen by the provider composition root.
    pub(crate) instruments: I,
    /// Every manifest of the repository.
    available: Vec<ManifestFile>,
}

impl<I> ManifestReadingPipAdapter<I> {
    /// The adapter over every manifest of the run's repository.
    #[must_use = "returns a value that should be used by the caller"]
    pub(crate) fn new(instruments: I, available: Vec<ManifestFile>) -> Self {
        Self {
            instruments,
            available,
        }
    }
}

impl<I: ryo_language::Instruments> ManifestReadingPort for ManifestReadingPipAdapter<I> {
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
                let mut reading = read_manifest(
                    &ManifestPath(manifest.path.as_ref().into()),
                    ryo_language::NameText::from(manifest.text.as_ref()),
                    &self.available,
                );
                if demand == MetadataDemand::Diagnostics {
                    reading.declaration = None;
                }
                reading
            },
        )
    }
}

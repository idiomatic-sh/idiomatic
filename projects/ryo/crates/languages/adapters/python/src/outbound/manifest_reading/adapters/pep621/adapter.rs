//! The `pep621` adapter of the manifest reading port: the `[project]`, `[dependency-groups]` and `[build-system]` tables of a `pyproject.toml`
//! read into the port's own types. The library's names stop here.

use ryo_language::{FilePath, ManifestFile, ManifestName};

use super::constants::MANIFESTS;
use crate::domain::packages::types::MetadataDemand;
use crate::domain::patterns::constants::SEPARATOR;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;
use crate::outbound::manifest_reading::types::Claim;
use crate::outbound::manifest_reading::types::ManifestRead;

/// The `pep621` manifest reading adapter.
#[derive(Debug)]
pub(crate) struct ManifestReadingPep621Adapter<I, P, D> {
    /// Selected grammar and measuring kit.
    pub(crate) policies: crate::outbound::manifest_reading::types::ManifestPolicies<I, P, D>,
}

impl<
    I: ryo_language::Instruments,
    P: crate::domain::packages::interface::Packages + Send + Sync,
    D: crate::domain::dependencies::interface::RequirementSyntax + Send + Sync,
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
        self.policies.instruments.measure(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ManifestReadingPep621Adapter.read)
            )),
            || self.read_text(ryo_language::NameText::from(manifest.text.as_ref()), demand),
        )
    }
}

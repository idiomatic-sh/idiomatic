//! The manifest port, implemented with `toml`: a `Cargo.toml` and a `.cargo/config.toml` are read into the port's own types. The
//! library's names stop here.

use crate::domain::paths::types::FileText;
use crate::domain::rust_targets::types::Config;
use crate::domain::rust_targets::types::Manifest;
use crate::outbound::manifest::errors::ManifestError;
use crate::outbound::manifest::interface::ManifestOutboundPort;

/// The `toml` manifest adapter.
#[derive(Debug)]
pub(crate) struct ManifestTomlAdapter<I> {
    /// Kit chosen by the provider composition root.
    pub(crate) instruments: I,
}

impl<I: ryo_language::Instruments> ManifestOutboundPort for ManifestTomlAdapter<I> {
    fn read(&self, text: &FileText) -> Result<Manifest, ManifestError> {
        self.instruments.measure(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ManifestTomlAdapter.read)
            )),
            || Manifest::try_from(&*text.0),
        )
    }

    fn configuration(&self, text: &FileText) -> Result<Config, ManifestError> {
        Config::try_from(&*text.0)
    }
}

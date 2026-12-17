//! The manifest port, implemented with `toml`: a `Cargo.toml` and a `.cargo/config.toml` are read into the port's own types. The
//! library's names stop here.
use crate::domain::paths::types::FileText;
use crate::domain::rust_targets::types::{Config, Manifest};
use crate::outbound::manifest::errors::ManifestError;
use crate::outbound::manifest::interface::ManifestOutboundPort;
use ryo_language::Instruments;
use ryo_language::PointName;

/// The `toml` manifest adapter.
#[derive(Debug)]
pub(super) struct ManifestTomlAdapter<I> {
    /// Kit chosen by the provider composition root.
    kit: I,
}

impl<I: Instruments> ManifestTomlAdapter<I> {
    /// Bind the caller's measuring kit.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit }
    }
}

impl<I: Instruments> ManifestOutboundPort for ManifestTomlAdapter<I> {
    fn read(&self, text: &FileText) -> Result<Manifest, ManifestError> {
        self.kit.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ManifestTomlAdapter.read)
            )),
            || Manifest::try_from(&*text.0),
        )
    }

    fn configuration(&self, text: &FileText) -> Result<Config, ManifestError> {
        self.kit.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ManifestTomlAdapter.configuration)
            )),
            || Config::try_from(&*text.0),
        )
    }
}

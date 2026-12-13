//! The conditions port, implemented with `cargo-platform`.

use std::str::FromStr as _;

use crate::domain::conditions::types::PlatformCondition;
use crate::domain::rust_targets::types::Platform;
use crate::outbound::conditions::interface::ConditionsOutboundPort;

/// The `cargo-platform` conditions adapter.
#[derive(Debug)]
pub(crate) struct ConditionsCargoPlatformAdapter<I> {
    /// Kit chosen by the provider composition root.
    pub(crate) instruments: I,
}

impl<I: ryo_language::Instruments> ConditionsOutboundPort for ConditionsCargoPlatformAdapter<I> {
    fn show(&self, platform: &Platform) -> PlatformCondition {
        self.instruments.measure(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ConditionsCargoPlatformAdapter.show)
            )),
            || {
                let written = platform.0.trim();
                PlatformCondition(
                    cargo_platform::Platform::from_str(written)
                        .map_or_else(|_| written.into(), |parsed| parsed.to_string().into()),
                )
            },
        )
    }
}

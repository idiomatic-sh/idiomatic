//! The conditions port, implemented with `cargo-platform`.
use crate::domain::conditions::types::PlatformCondition;
use crate::domain::rust_targets::types::Platform;
use crate::outbound::conditions::interface::ConditionsOutboundPort;
use cargo_platform::Platform as CargoPlatformPlatform;
use ryo_language::Instruments;
use ryo_language::PointName;
use std::str::FromStr as _;

/// The `cargo-platform` conditions adapter.
#[derive(Debug)]
pub(super) struct ConditionsCargoPlatformAdapter<I> {
    /// Kit chosen by the provider composition root.
    kit: I,
}

impl<I: Instruments> ConditionsCargoPlatformAdapter<I> {
    /// Bind the caller's measuring kit.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit }
    }
}

impl<I: Instruments> ConditionsOutboundPort for ConditionsCargoPlatformAdapter<I> {
    fn show(&self, platform: &Platform) -> PlatformCondition {
        self.kit.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ConditionsCargoPlatformAdapter.show)
            )),
            || {
                let written = platform.0.trim();
                PlatformCondition(
                    CargoPlatformPlatform::from_str(written)
                        .map_or_else(|_| written.into(), |parsed| parsed.to_string().into()),
                )
            },
        )
    }
}

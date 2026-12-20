//! Implementation of `Conditions`.
use super::interface::ConditionsServicePort;
use super::types::{PendingPlatforms, PlatformCondition};
use crate::domain::paths::interface::PathsServicePort as Paths;
use crate::domain::paths::types::Asked;
use crate::domain::rust_targets::types::Platform;
use ryo_language::Instruments;
use ryo_language::PointName;

/// Measured service implementing `Conditions`.
#[derive(Clone, Debug)]
pub(super) struct ConditionsService<I, P> {
    /// Repository path conventions.
    paths: P,
    /// Recorder selected for this project worker.
    instruments: I,
}

impl<I: Instruments, P: Paths> ConditionsService<I, P> {
    /// Bind the project worker to the selected policies and recorder.
    pub(super) const fn new(paths: P, instruments: I) -> Self {
        Self { paths, instruments }
    }
}

impl<Kit: Instruments, P: Paths> ConditionsServicePort for ConditionsService<Kit, P> {
    fn unconditional(&self) -> PlatformCondition {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ConditionsService.unconditional)
            )),
            PlatformCondition::default,
        )
    }
    fn pending(&self, asked: &mut Asked<Platform, PlatformCondition>) -> PendingPlatforms {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ConditionsService.pending)
            )),
            || PendingPlatforms(self.paths.pending(asked).0),
        )
    }
}

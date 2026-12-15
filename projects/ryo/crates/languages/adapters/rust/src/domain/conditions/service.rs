//! Implementation of `Conditions`.
use super::interface::{Batch, Conditions};
use super::types::{PlatformBatch, PlatformCondition};
use crate::domain::paths::interface::Paths;
use crate::domain::paths::types::Asked;
use crate::domain::rust_targets::types::Platform;
use ryo_language::{Instruments, PointName};

/// Stateless service implementing `Conditions`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ConditionsService;

impl Conditions for ConditionsService {
    type Batch<I: Instruments, P: Paths> = PlatformBatch<I, P>;
    fn unconditional(&self) -> PlatformCondition {
        PlatformCondition::default()
    }
}

impl<I: Instruments, P: Paths> Batch for PlatformBatch<I, P> {
    type Paths = P;
    type Instruments = I;
    fn new(paths: P, instruments: I) -> Self {
        Self { paths, instruments }
    }
    fn resolve(
        &self,
        pending: &mut Asked<Platform, PlatformCondition>,
        show: impl FnMut(&Platform) -> PlatformCondition,
    ) {
        if pending.wanted.is_empty() {
            return;
        }
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PlatformBatch.resolve)
            )),
            || self.paths.fulfil(pending, show),
        );
    }
}

//! Implementation of `Conditions`.

use super::interface::Conditions;
use super::types::PlatformCondition;
use crate::domain::paths::interface::Paths;

/// Worker-bound service implementing `Conditions`.
#[derive(Clone, Debug)]
pub(crate) struct ConditionsService<Kit, P> {
    /// Fulfils pending platform requests.
    paths: P,
    /// Recorder selected by the provider.
    instruments: Kit,
}

impl<Kit: ryo_language::Instruments, P: Paths> ConditionsService<Kit, P> {
    /// Select the provider's conditions policy.
    pub(crate) const fn new(paths: P, instruments: Kit) -> Self {
        Self { paths, instruments }
    }
}

impl<Kit: ryo_language::Instruments, P: Paths> Conditions for ConditionsService<Kit, P> {
    fn unconditional(&self) -> PlatformCondition {
        PlatformCondition::default()
    }
}

impl<I: ryo_language::Instruments, P: Paths> super::interface::Batch for ConditionsService<I, P> {
    fn resolve(
        &self,
        pending: &mut crate::domain::paths::types::Asked<
            crate::domain::rust_targets::types::Platform,
            PlatformCondition,
        >,
        show: impl FnMut(&crate::domain::rust_targets::types::Platform) -> PlatformCondition,
    ) {
        if pending.wanted.is_empty() {
            return;
        }
        // Preserve the platform batch point across the merger of both condition operations.
        self.instruments.measure(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PlatformBatch.resolve)
            )),
            || self.paths.fulfil(pending, show),
        );
    }
}

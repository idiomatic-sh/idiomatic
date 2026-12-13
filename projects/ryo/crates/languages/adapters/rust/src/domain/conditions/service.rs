//! Implementation of `Conditions`.

use super::interface::Conditions;
use super::types::PlatformCondition;

/// Worker-bound service implementing `Conditions`.
#[derive(Clone, Debug)]
pub(crate) struct ConditionsService<Kit> {
    /// Recorder selected by the provider.
    instruments: Kit,
}

impl<Kit: ryo_language::Instruments> ConditionsService<Kit> {
    /// Select the provider's conditions policy.
    pub(crate) const fn new(instruments: Kit) -> Self {
        Self { instruments }
    }
}

impl<Kit: ryo_language::Instruments> Conditions for ConditionsService<Kit> {
    type Batch<I: ryo_language::Instruments, P: crate::domain::paths::interface::Paths> =
        super::types::PlatformBatch<I, P>;
    fn unconditional(&self) -> PlatformCondition {
        self.instruments.measure_leaf(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ConditionsService.unconditional)
            )),
            PlatformCondition::default,
        )
    }
}

impl<I: ryo_language::Instruments, P: crate::domain::paths::interface::Paths>
    super::interface::Batch for super::types::PlatformBatch<I, P>
{
    type Paths = P;
    type Instruments = I;
    fn new(paths: P, instruments: I) -> Self {
        Self { paths, instruments }
    }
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

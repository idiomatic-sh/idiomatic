//! Implementation of `Conditions`.

use super::interface::Conditions;
use super::types::PlatformCondition;

/// Stateless service implementing `Conditions`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ConditionsService;

impl Conditions for ConditionsService {
    type Batch<'i, I: ryo_language::Instruments + 'i> = super::types::PlatformBatch<'i, I>;
    fn batch<'i, I>(&self, instruments: &'i I) -> Self::Batch<'i, I>
    where
        I: ryo_language::Instruments,
    {
        super::types::PlatformBatch { instruments }
    }

    fn unconditional(&self) -> PlatformCondition {
        PlatformCondition::default()
    }
}

impl<I: ryo_language::Instruments> super::interface::Batch for super::types::PlatformBatch<'_, I> {
    fn resolve(
        &self,
        pending: &mut crate::domain::paths::types::Asked<
            crate::domain::rust_targets::types::Platform,
            PlatformCondition,
        >,
        show: impl FnMut(&crate::domain::rust_targets::types::Platform) -> PlatformCondition,
    ) {
        use crate::domain::paths::{interface::Paths as _, service::PathsService};
        if pending.wanted.is_empty() {
            return;
        }
        self.instruments.measure(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PlatformBatch.resolve)
            )),
            || PathsService.fulfil(pending, show),
        );
    }
}

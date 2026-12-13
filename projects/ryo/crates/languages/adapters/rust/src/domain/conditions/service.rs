//! Implementation of `Conditions`.

use super::interface::Conditions;
use super::types::PlatformCondition;

/// Stateless service implementing `Conditions`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ConditionsService;

impl Conditions for ConditionsService {
    type Batch<I: ryo_language::Instruments, P: crate::domain::paths::interface::Paths> =
        super::types::PlatformBatch<I, P>;
    fn unconditional(&self) -> PlatformCondition {
        PlatformCondition::default()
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
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PlatformBatch.resolve)
            )));
        self.paths.fulfil(pending, show);
        self.instruments.leave(mark, &[]);
    }
}

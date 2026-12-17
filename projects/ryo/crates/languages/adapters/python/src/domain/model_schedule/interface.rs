//! The `model_schedule` concept's interface.

use super::types::ScheduleSource;
use crate::domain::model::types::BindingSchedule;

/// The `model_schedule` concept interface.
pub(crate) trait ModelScheduleServicePort {
    /// Builds the schedule of one file: the module's phase, then every later phase in the order it was defined.
    fn build(&self, model: &mut BindingSchedule, source: ScheduleSource<'_, '_, '_>);
}

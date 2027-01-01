//! Component factory constructing the measured LPT schedule service.

use super::interface::ScheduleServicePort;
use super::service::ScheduleService;
use instrumentation::Instruments;

/// Construct the measured schedule service bound to `instruments`.
pub(crate) fn new(instruments: impl Instruments) -> impl ScheduleServicePort + Clone {
    ScheduleService::new(instruments)
}

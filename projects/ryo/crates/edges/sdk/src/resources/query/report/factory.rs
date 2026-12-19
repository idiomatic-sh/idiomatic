//! Bind the reporting policy, mode, and measurement kit to the session report entry.

use super::entry::ReportEntryService;
use super::interface::ReportEntryServicePort;
use super::types::{ReportSinkSpec, RoundPolicy};
use instrumentation::Instruments;

/// Keep the same sink mode, round filter, and measurement kit throughout the session.
pub(crate) fn new(
    spec: ReportSinkSpec,
    policy: RoundPolicy,
    instruments: impl Instruments,
) -> impl ReportEntryServicePort {
    ReportEntryService::new(spec, policy, instruments)
}

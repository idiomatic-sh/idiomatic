//! Bind a reporting policy, sink mode, and measurement kit.

use super::interface::ReportEntryServicePort;
use super::types::{ReportSinkSpec, RoundPolicy};
use instrumentation::Instruments;

/// Keep the same sink mode, round filter, and measurement kit throughout the session.
pub(crate) fn build(
    spec: ReportSinkSpec,
    policy: RoundPolicy,
    instruments: impl Instruments,
) -> impl ReportEntryServicePort {
    super::factory::new(spec, policy, instruments)
}

//! Construct the component behind its contract.
use crate::expansion::concepts::state::interface::StateServicePort;
use crate::partition::concepts::origin::interface::OriginServicePort;

use crate::partition::concepts::columns::interface::ColumnsServicePort;

use super::interface::PushdownServicePort;
use super::service::PushdownService;
use crate::partition::concepts::locality::interface::LocalityServicePort;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub fn new(
    state: impl StateServicePort,
    columns: impl ColumnsServicePort,
    origin: impl OriginServicePort,
    instruments: impl Instruments,
    locality: impl LocalityServicePort,
) -> impl PushdownServicePort {
    PushdownService::new(state, columns, origin, instruments, locality)
}

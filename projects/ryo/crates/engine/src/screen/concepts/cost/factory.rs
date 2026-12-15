//! Construct a cost pass without selecting a compaction or price policy.
use super::interface::CostServicePort;
use super::service::CostService;
use super::types::WitnessFamily;
use crate::screen::concepts::compact::interface::CompactServicePort;
use instrumentation::Instruments;
use ryo_table::table::types::Count;

/// Bind both policies and the preparation recorder.
pub(crate) fn new<C, P, I>(compactor: C, price: P, instruments: I) -> impl CostServicePort
where
    C: CompactServicePort,
    P: Fn(WitnessFamily) -> Count + Send + Sync,
    I: Instruments,
{
    CostService::new(compactor, price, instruments)
}

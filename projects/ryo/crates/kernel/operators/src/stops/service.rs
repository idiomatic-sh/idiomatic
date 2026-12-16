//! Early emptiness shares the matchers used by active scans.
use super::interface::StopsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::stop_file::interface::StopFileServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Policies shared by all files of one worker.
#[derive(Clone, Debug)]
pub(super) struct StopsService<D, Prefix> {
    /// Early emptiness rules.
    decision: D,
    /// Syntax worker selected by the caller.
    prefix: Prefix,
}
impl<D: StopFileServicePort, Prefix: PrefixServicePort> StopsService<D, Prefix> {
    /// Retain both caller-selected policies. Count worker setups independently
    /// of per-file bindings. Preparing either dependency is outside this point.
    pub(super) fn new(decision: D, prefix: Prefix, instruments: &impl Instruments) -> Self {
        let start = instruments.enter(super::constants::POLICY.into());
        let selected = Self { decision, prefix };
        instruments.leave(start, &[]);
        selected
    }
}
impl<S: Tables, D: StopFileServicePort, Prefix: PrefixServicePort> StopsServicePort<S>
    for StopsService<D, Prefix>
{
    type Selection = D::Selection;
    type Prefix = Prefix;
    type Decision = D;
    fn prefix(&self) -> &Self::Prefix {
        &self.prefix
    }
    fn decision(&self) -> &Self::Decision {
        &self.decision
    }
}

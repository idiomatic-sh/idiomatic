//! Shared worker setup for captured and synthetic engine workloads.
use crate::fake_store;
use instrumentation::{Instruments, Off};
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::interface::TableServicePort;
use ryo_tree::trees::interface::TreesServicePort;

/// Services selected before the recording clock starts.
#[derive(Clone)]
pub(crate) struct Workers<I, D, O, T, A, Prefix> {
    /// Prefix evaluator sharing the selected file lookup.
    pub(crate) prefix: Prefix,
    /// Recorder shared with the engine worker.
    pub(crate) kit: I,
    /// Record literal preparation and per-file dictionary operations on this worker.
    pub(crate) dictionaries: D,
    /// Infrastructure outside the selected component's measurement scope.
    pub(crate) unmeasured: O,
    /// Reusable file readers and syntax lookups.
    pub(crate) trees: T,
    /// Table services sharing the worker's recorder.
    pub(crate) table: A,
}

/// Bind the recording worker and the independent setup dictionaries before replay.
pub(crate) fn bind<I>(
    kit: I,
) -> Workers<
    I,
    impl InternServicePort<Instruments = I>,
    impl InternServicePort<Instruments = Off>,
    impl TreesServicePort,
    impl TableServicePort + 'static,
    impl PrefixServicePort,
>
where
    I: Instruments,
{
    let trees = fake_store::trees(kit.clone());
    let prefix = ryo_operators::factory::new(kit.clone(), trees.lookup().clone()).prefix();
    Workers {
        trees,
        prefix,
        table: fake_store::table(kit.clone()),
        dictionaries: ryo_symbols::factory::new(kit.clone()),
        unmeasured: ryo_symbols::factory::new(Off),
        kit,
    }
}

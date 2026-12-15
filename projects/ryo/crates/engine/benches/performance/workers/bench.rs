//! Shared worker setup for captured and synthetic engine workloads.

use crate::fake_store;

/// Services selected before the recording clock starts.
#[derive(Clone)]
pub(crate) struct Workers<I, D, O, T, A> {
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
    impl ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    impl ryo_symbols::intern::interface::InternServicePort<Instruments = instrumentation::Off>,
    impl ryo_tree::trees::interface::TreesServicePort,
    impl ryo_table::table::interface::TableServicePort + 'static,
>
where
    I: instrumentation::Instruments,
{
    Workers {
        trees: fake_store::trees(kit.clone()),
        table: fake_store::table(kit.clone()),
        dictionaries: ryo_symbols::factory::new(kit.clone()),
        unmeasured: ryo_symbols::factory::new(instrumentation::Off),
        kit,
    }
}

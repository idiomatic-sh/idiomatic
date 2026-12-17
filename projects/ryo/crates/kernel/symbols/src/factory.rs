//! Bind the caller's history and lookup policies to a dictionary worker.
use crate::intern::interface::InternServicePort;
use crate::lookup::interface::LookupServicePort;
use crate::probe::interface::ProbeServicePort;
use instrumentation::Instruments;

/// Use one reader and its selected history for both publication and prehashed probes.
///
/// The dictionary implementation and its internal constructor stay private.
///
/// ```compile_fail,E0603
/// use ryo_symbols::intern::factory::new;
/// ```
///
/// ```compile_fail,E0603
/// use ryo_symbols::history::service::HistoryService;
/// ```
#[must_use = "open a layer or a seeded worker with the returned dictionary service"]
pub fn new<I>(
    kit: I,
    lookup: impl LookupServicePort + ProbeServicePort,
) -> impl InternServicePort<Instruments = I>
where
    I: Instruments,
{
    crate::intern::factory::new(kit, lookup)
}

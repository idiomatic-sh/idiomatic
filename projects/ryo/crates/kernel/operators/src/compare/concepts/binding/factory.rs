//! Bind the selected resolver and its recorder for one expression traversal.
use super::interface::BindingServicePort;
use super::service::BindingService;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;

/// Use the selected dictionary service for both literal resolution and row preparation.
pub fn new<I, W>(kit: I, words: W) -> impl BindingServicePort<Words = W>
where
    I: Instruments,
    W: InternServicePort,
{
    BindingService::new(kit, words)
}

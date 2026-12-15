//! Construct the component behind its contract.
use super::interface::Decoded;
use super::service::Binary64Writer;
use instrumentation::Instruments;

/// Retain the worker recorder across all numeric rows.
pub(crate) fn new(instruments: impl Instruments) -> impl Decoded + Send + Sync + 'static {
    Binary64Writer::new(instruments)
}

//! Select the worker policy for keyed probe decisions.
use super::interface::KeyedServicePort;
use super::service::KeyedService;
use instrumentation::Instruments;

/// Retain the worker recorder across all probe decisions.
pub fn new<I>(kit: I) -> impl KeyedServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    KeyedService::new(kit)
}

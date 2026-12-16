//! Choose the flat compiler used for each set of open columns.
use super::interface::FlatEvalServicePort;
use super::service::FlatEvalService;
use instrumentation::Instruments;

/// Bind the worker recorder before the first scan opens.
pub fn new<I>(kit: I) -> impl FlatEvalServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    FlatEvalService::new(kit)
}

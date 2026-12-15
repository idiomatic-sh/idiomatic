//! Construct the component behind its contract.
use super::interface::PrefixPatternEvalServicePort;
use super::service::PrefixPatternEvalService;
use crate::run::concepts::prefix_match::interface::PrefixMatchServicePort;

/// Bind the selected collaborators for the current syntax pass.
pub(crate) fn new<M>(pass: &M) -> impl PrefixPatternEvalServicePort + '_
where
    M: PrefixMatchServicePort,
{
    PrefixPatternEvalService { pass }
}

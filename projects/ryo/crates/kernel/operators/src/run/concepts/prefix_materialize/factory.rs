//! Construct the component behind its contract.
use super::interface::PrefixMaterializeServicePort;
use super::service::PrefixMaterializeService;
use crate::run::concepts::prefix_match::interface::PrefixMatchServicePort;
use crate::run::concepts::prefix_pattern_eval::interface::PrefixPatternEvalServicePort;

/// Bind the selected collaborators for the current syntax pass.
pub(crate) fn new<'a, M, P>(pass: &'a M, patterns: &'a P) -> impl PrefixMaterializeServicePort + 'a
where
    M: PrefixMatchServicePort,
    P: PrefixPatternEvalServicePort,
{
    PrefixMaterializeService { pass, patterns }
}

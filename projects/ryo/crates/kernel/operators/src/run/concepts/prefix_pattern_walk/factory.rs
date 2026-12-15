//! Construct the component behind its contract.
use super::interface::PrefixPatternWalkServicePort;
use super::service::PrefixPatternWalkService;
use super::types::PatternEvalCtx;
use crate::run::concepts::prefix_match::interface::PrefixMatchServicePort;

/// Bind the selected collaborators for the current syntax pass.
pub(crate) fn new<'a, M>(
    pass: &'a M,
    frame: PatternEvalCtx<'a>,
) -> impl PrefixPatternWalkServicePort + 'a
where
    M: PrefixMatchServicePort,
{
    PrefixPatternWalkService { pass, frame }
}

//! Construct the component behind its contract.
use super::interface::PrefixUnionServicePort;
use super::service::PrefixUnionService;
use crate::run::concepts::prefix_materialize::interface::PrefixMaterializeServicePort;
use crate::run::concepts::prefix_pattern_eval::interface::PrefixPatternEvalServicePort;

/// Bind the selected collaborators for the current syntax pass.
pub(crate) fn new<'a, I, P, U>(
    instruments: &'a I,
    patterns: &'a P,
    tables: &'a U,
) -> impl PrefixUnionServicePort + 'a
where
    I: instrumentation::Instruments,
    P: PrefixPatternEvalServicePort,
    U: PrefixMaterializeServicePort,
{
    PrefixUnionService {
        instruments,
        patterns,
        tables,
    }
}

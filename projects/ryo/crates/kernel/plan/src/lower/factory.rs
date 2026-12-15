//! Bind the caller's complete lowering graph behind the lowerer contract.
use super::service::{CutPolicies, LowerService};
use crate::expansion::interface::ExpansionServicePort;
use crate::kind_check::interface::KindCheck;
use crate::lower::interface::{LowerServicePort, MergeSessionsServicePort};
use crate::lower::types::LowerParts;
use crate::partition::concepts::pushdown::interface::PushdownServicePort;
use crate::partition::interface::PartitionServicePort;
use crate::passes::interface::PassesServicePort;
use crate::typing::interface::TypingServicePort;
use instrumentation::Instruments;

/// Infer the service environment directly from the chosen collaborators.
pub(crate) fn new<S, X, K, T, P, R, I>(
    parts: LowerParts<S, X, K, T, P, R, I>,
    cut_filters: impl PushdownServicePort,
) -> impl LowerServicePort
where
    S: MergeSessionsServicePort,
    X: ExpansionServicePort,
    K: KindCheck,
    T: TypingServicePort,
    P: PassesServicePort,
    R: PartitionServicePort,
    I: Instruments,
{
    LowerService::<(LowerParts<S, X, K, T, P, R, I>, _)>::new(
        parts.sessions,
        parts.expand,
        parts.kind_check,
        parts.typing,
        parts.passes,
        CutPolicies {
            partition: parts.partition,
            cut_filters,
        },
        parts.instruments,
    )
}

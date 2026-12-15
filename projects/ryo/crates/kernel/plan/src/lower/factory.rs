//! Bind the caller's complete lowering graph behind the lowerer contract.

use crate::expansion::interface::Expand;
use crate::kind_check::interface::KindCheck;
use crate::lower::interface::{LowerServicePort, MergeSessionsServicePort};
use crate::lower::types::LowerParts;
use crate::partition::interface::Partition;
use crate::passes::interface::Passes;
use crate::typing::interface::TypingServicePort;
use instrumentation::Instruments;

/// Infer the service environment directly from the chosen collaborators.
pub(crate) fn new<S, X, K, T, P, R, I>(
    parts: LowerParts<S, X, K, T, P, R, I>,
) -> impl LowerServicePort
where
    S: MergeSessionsServicePort,
    X: Expand,
    K: KindCheck,
    T: TypingServicePort,
    P: Passes,
    R: Partition,
    I: Instruments,
{
    super::service::LowerService::<LowerParts<S, X, K, T, P, R, I>>::new(
        parts.sessions,
        parts.expand,
        parts.kind_check,
        parts.typing,
        parts.passes,
        parts.partition,
        parts.instruments,
    )
}

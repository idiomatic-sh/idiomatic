//! Bind the caller's graph sharing and normalization policies.
use super::interface::{MergePasses, MergeServicePort};
use super::service::MergeService;
use crate::expansion::concepts::state::interface::StateServicePort;
use crate::lower::concepts::bases::interface::BasesServicePort;
use crate::lower::concepts::canonical::interface::CanonicalServicePort;
use crate::lower::concepts::cse::interface::CseServicePort;
use crate::lower::concepts::intern::interface::InternServicePort;
use crate::lower::concepts::split::interface::SplitServicePort;
use crate::lower::concepts::unfold::interface::UnfoldServicePort;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;

/// Retain the chosen passes for all merges through this planner.
pub fn new<B, W, A, U, S, O, I, N>(
    state: impl StateServicePort,
    passes: MergePasses<B, W, A, U, S>,
    operators: O,
    instruments: I,
    normalization: N,
) -> impl MergeServicePort
where
    B: BasesServicePort,
    W: CseServicePort,
    A: InternServicePort,
    U: UnfoldServicePort,
    S: SplitServicePort,
    O: OperatorCatalogServicePort,
    I: Instruments,
    N: CanonicalServicePort,
{
    MergeService::new(state, passes, operators, instruments, normalization)
}

//! Construct the component behind its contract.
use super::interface::{ExpansionParts, ExpansionServicePort};
use super::service::ExpansionService;
use crate::deduplication::interface::DeduplicationServicePort;
use crate::expansion::concepts::fragment_statements::interface::FragmentStatementsServicePort;
use crate::expansion::concepts::join::interface::JoinServicePort;
use crate::expansion::concepts::pack::interface::PackServicePort;
use crate::expansion::concepts::relations::interface::RelationsServicePort;
use crate::expansion::concepts::select_conditions::interface::SelectConditionsServicePort;
use crate::expansion::concepts::state::interface::StateServicePort;
use crate::operators::interface::OperatorsServicePort;
use instrumentation::Instruments;
use ryo_operators::OperatorCatalog;

/// Bind the pack graph, operator policy and recorder.
pub(crate) fn new<R, U, F, J, T, S>(
    parts: ExpansionParts<R, U, F, J, T, S>,
    operators: impl OperatorCatalog + Send + Sync,
    arguments: impl DeduplicationServicePort,
    calls: impl OperatorsServicePort,
    instruments: impl Instruments,
) -> impl ExpansionServicePort
where
    R: RelationsServicePort,
    U: PackServicePort,
    F: FragmentStatementsServicePort,
    J: JoinServicePort,
    T: SelectConditionsServicePort,
    S: StateServicePort,
{
    ExpansionService::new(parts, operators, arguments, calls, instruments)
}

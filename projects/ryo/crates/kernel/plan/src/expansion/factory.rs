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
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;

/// Bind the pack graph, operator policy and recorder.
pub fn new<R, P, F, J, C, S>(
    parts: ExpansionParts<R, P, F, J, C, S>,
    operators: impl OperatorCatalogServicePort + Send + Sync,
    arguments: impl DeduplicationServicePort,
    calls: impl OperatorsServicePort,
    instruments: impl Instruments,
) -> impl ExpansionServicePort
where
    R: RelationsServicePort,
    P: PackServicePort,
    F: FragmentStatementsServicePort,
    J: JoinServicePort,
    C: SelectConditionsServicePort,
    S: StateServicePort,
{
    ExpansionService::new(parts, operators, arguments, calls, instruments)
}

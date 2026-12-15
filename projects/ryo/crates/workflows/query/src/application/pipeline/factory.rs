//! Bind one query pipeline to the caller's graph and execution policies.

use super::interface::PipelineDomain;
use super::interface::PipelineServicePort;
use super::service::PipelineService;
use super::types::UnclaimedPolicy;
use crate::inbound::use_cases::query::types::PipelineEnv;
use crate::inbound::use_cases::query::types::PipelineParts;

use ryo_engine::RowKeeping;

/// Allocate the bounded admission cache once for this session.
#[must_use = "use the bound pipeline to execute a batch"]
pub(crate) fn new<E>(
    parts: PipelineParts<E>,
    domain: PipelineDomain<E::Instruments>,
    row_keeping: RowKeeping,
    unclaimed_policy: UnclaimedPolicy,
) -> impl PipelineServicePort
where
    E: PipelineEnv,
{
    PipelineService::new(parts, domain, row_keeping, unclaimed_policy)
}

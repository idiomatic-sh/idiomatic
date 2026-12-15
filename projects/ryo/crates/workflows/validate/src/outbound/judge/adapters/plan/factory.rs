//! Builds the `judge` port adapters by constructor injection.

use super::adapter::JudgePlanAdapter;
use crate::outbound::judge::interface::JudgeOutboundPort;
use instrumentation::Instruments;
use ryo_plan::lower::{errors::PlanError, types::JudgedQuery};
use ryo_relations::description::types::KindVocabularies;
use ryo_ryoql::CheckedQuery;

/// Wraps the plan's lower service as the `judge` port. The caller chooses the worker and recorder.
#[must_use = "Pass the judge port into the validation factory."]
pub(crate) fn new<L, I>(judge: L, kit: I) -> impl JudgeOutboundPort
where
    L: Fn(&CheckedQuery, &KindVocabularies) -> Result<JudgedQuery, PlanError> + Send + Sync,
    I: Instruments,
{
    JudgePlanAdapter::new(judge, kit)
}

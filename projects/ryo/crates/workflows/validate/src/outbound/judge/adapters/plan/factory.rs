//! Builds the `judge` port adapters by constructor injection.

use super::adapter::JudgePlanAdapter;
use crate::outbound::judge::interface::JudgeOutboundPort;
use instrumentation::Instruments;
use ryo_plan::lower::{errors::PlanError, types::JudgedQuery};
use ryo_relations::description::types::KindVocabularies;
use ryo_ryoql::check::types::CheckedQuery;

/// Bind the caller's judgment operation and recorder to the judge port.
#[must_use = "Pass the judge port into the validation factory."]
pub(crate) fn new<J, I>(judge: J, kit: I) -> impl JudgeOutboundPort
where
    J: Fn(&CheckedQuery, &KindVocabularies) -> Result<JudgedQuery, PlanError> + Send + Sync,
    I: Instruments,
{
    JudgePlanAdapter::new(judge, kit)
}

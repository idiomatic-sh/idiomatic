//! Builds the `check` port adapters by constructor injection.

use super::adapter::CheckRyoqlAdapter;
use crate::outbound::check::interface::CheckOutboundPort;
use instrumentation::Instruments;
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::types::{CheckedQuery, QueryRequest, QuerySummary};
use ryo_ryoql::query_tokens::types::{Attribution, QueryView};

/// Bind the caller's check, summary, and locate operations and recorder to the `check` port.
#[must_use = "Pass the check port into the validation factory."]
pub(crate) fn new<C, S, L, I>(check: C, summary: S, locate: L, kit: I) -> impl CheckOutboundPort
where
    C: Fn(QueryRequest) -> Result<CheckedQuery, CheckError> + Send + Sync,
    S: Fn(&CheckedQuery) -> QuerySummary + Send + Sync,
    L: Fn(&CheckedQuery, QueryView<'_>) -> Attribution + Send + Sync,
    I: Instruments,
{
    CheckRyoqlAdapter::new(check, summary, locate, kit)
}

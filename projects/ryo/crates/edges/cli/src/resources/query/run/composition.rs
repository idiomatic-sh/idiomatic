//! Use one construction path for production and replacement workflows.
use super::interface::RunCommandServicePort;
use crate::output::ReportWriterServicePort;
use crate::output::render::interface::RenderOutboundPort;
use instrumentation::Instruments;
use ryo_language::author::types::RootPath;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;

/// Bind the caller's selections for one run.
#[must_use = "run the selected command"]
pub(crate) fn build(
    operation: impl QueryUseCase,
    writer: impl ReportWriterServicePort,
    render: impl RenderOutboundPort,
    start: RootPath,
    kit: impl Instruments,
) -> impl RunCommandServicePort {
    super::factory::new(operation, writer, render, start, kit)
}

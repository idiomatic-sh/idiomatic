//! Bind the selected provider, encoder and invocation's destination.
use super::command::RunCommandService;
use super::interface::RunCommandServicePort;
use crate::output::ReportWriterServicePort;
use crate::output::render::interface::RenderOutboundPort;
use instrumentation::Instruments;
use ryo_language::author::types::RootPath;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;

/// Bind the caller's selections for one run.
#[must_use = "run the selected command"]
pub(crate) fn new(
    operation: impl QueryUseCase,
    writer: impl ReportWriterServicePort,
    render: impl RenderOutboundPort,
    start: RootPath,
    kit: impl Instruments,
) -> impl RunCommandServicePort {
    RunCommandService::new(operation, writer, render, start, kit)
}

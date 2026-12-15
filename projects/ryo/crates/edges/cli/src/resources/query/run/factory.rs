//! Bind the selected provider, encoder and invocation's destination.
use super::command::RunCommandService;
use super::interface::RunCommandServicePort;
use crate::output::render::interface::{Render, ReportWriter};
use instrumentation::Instruments;
use ryo_language::RootPath;
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase;

/// Bind the caller's selections for one run.
#[must_use = "run the selected command"]
pub(crate) fn new(
    operation: impl RowsUseCase,
    writer: impl ReportWriter,
    render: impl Render,
    start: RootPath,
    kit: impl Instruments,
) -> impl RunCommandServicePort {
    RunCommandService::new(operation, writer, render, start, kit)
}

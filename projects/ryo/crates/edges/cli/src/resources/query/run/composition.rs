//! Use one construction path for production and replacement workflows.
use super::interface::RunCommandServicePort;
use crate::output::render::interface::{Render, ReportWriter};
use instrumentation::Instruments;
use ryo_language::RootPath;
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase;

/// Bind the caller's selections for one run.
#[must_use = "run the selected command"]
pub(crate) fn build(
    operation: impl RowsUseCase,
    writer: impl ReportWriter,
    render: impl Render,
    start: RootPath,
    kit: impl Instruments,
) -> impl RunCommandServicePort {
    super::factory::new(operation, writer, render, start, kit)
}

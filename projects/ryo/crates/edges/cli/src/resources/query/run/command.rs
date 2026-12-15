//! `query run`: execute a checked query and present its report.

use super::interface::RunCommandServicePort;
use super::interface::RunRefusal;
use crate::outcome::Outcome;
use crate::output::{PresentationServicePort as _, render::interface::Render};
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase;
use ryo_query::inbound::use_cases::rows::types::{RunReport, RunRequest};

/// Composed `query run` executor owning its pre-wired [`RowsUseCase`], report writer and selected render adapter.
pub(super) struct RunCommandService<U, W, R> {
    /// Pre-wired rows use case constructed once from composition settings and collaborators.
    rows_use_case: U,
    /// The report encoder bound to this invocation.
    writer: W,
    /// Render adapter selected for this invocation.
    render: R,
}

impl<U, W, R> RunCommandService<U, W, R> {
    /// Constructs a composed `query run` executor from the use case, report writer and render adapter.
    #[must_use = "invoke run() on RunCommandService"]
    pub(super) fn new(rows_use_case: U, writer: W, render: R) -> Self {
        Self {
            rows_use_case,
            writer,
            render,
        }
    }
}

impl<U: RowsUseCase, W: crate::output::render::interface::ReportWriter, R: Render>
    RunCommandService<U, W, R>
{
    /// Executes `request` once through the pre-wired [`RowsUseCase`].
    ///
    /// # Errors
    ///
    /// Returns [`RunRefusal::Failed`] on execution refusal or failure.
    fn execute(&self, request: RunRequest) -> Result<RunReport, RunRefusal> {
        self.rows_use_case.rows(request).map_err(RunRefusal::Failed)
    }

    /// Buffer a whole document until encoding succeeds, or stream lines directly.
    fn write_finished(
        &self,
        report: &RunReport,
        out: impl std::io::Write + Send,
    ) -> Result<(), RunRefusal> {
        let writer = &self.writer;
        crate::output::written(
            writer.document(),
            out,
            |stream| {
                writer
                    .write_report(report, stream)
                    .map_err(|error| super::schemas::unwritten(&error))
            },
            super::schemas::unwritten,
        )
    }
}

impl<U: RowsUseCase, W: crate::output::render::interface::ReportWriter, R: Render>
    RunCommandServicePort for RunCommandService<U, W, R>
{
    #[cfg(test)]
    fn answer(
        &self,
        request: RunRequest,
        out: impl std::io::Write + Send,
    ) -> Result<(), RunRefusal> {
        let report = self.execute(request)?;
        self.write_finished(&report, out)
    }

    /// Executes `request` first (while progress draws cleanly without an open pager), and only
    /// then opens the render's output stream (settling progress and spawning any pager) to print
    /// the finished `RunReport`.
    fn run(&self, request: RunRequest) -> Outcome {
        let render = &self.render;
        let report = match self.execute(request) {
            Ok(report) => report,
            Err(error) => return render.fail(&error, Outcome::Error),
        };
        let mut ended = Ok(());
        render.settle();
        let delivered = render.open_stream().and_then(|mut opened| {
            ended = opened
                .stream()
                .map_or(Ok(()), |out| self.write_finished(&report, out));
            opened.finish()
        });
        let outcome = crate::output::delivery(delivered, Outcome::Success);
        match super::schemas::delivered(ended) {
            Ok(()) => outcome,
            Err(error) => render.fail(&error, Outcome::Error),
        }
    }
}

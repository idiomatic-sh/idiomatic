//! Run one or more RyoQL queries over a repository and print their rows.
use super::interface::{RunCommandServicePort, RunInput};
use super::schemas::RunSchemaError as RunRefusal;
use crate::edge::CommandPoint;
use crate::outcome::Outcome;
use crate::output::render::interface::RenderOutboundPort;
use crate::output::{PresentationServicePort as _, ReportWriterServicePort};
use instrumentation::Instruments;
use ryo_language::author::types::RootPath;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{RunReport, RunRequest};

/// Composed `query run` command owning its unified query use case, report writer, and render.
pub(super) struct RunCommandService<U, W, R, I> {
    /// Pre-wired query use case supplying tabular rows.
    rows_use_case: U,
    /// Pre-wired report writer matching the selected render framing.
    writer: W,
    /// Selected render adapter for output delivery and diagnostics.
    render: R,
    /// Root path read at startup for request construction.
    start: RootPath,
    /// Measuring kit supplied by the command composition root.
    kit: I,
}

impl<U, W, R, I> RunCommandService<U, W, R, I> {
    /// Constructs a composed `query run` command from its wired collaborators.
    #[must_use = "invoke run() on RunCommandService"]
    pub(super) fn new(rows_use_case: U, writer: W, render: R, start: RootPath, kit: I) -> Self {
        Self {
            rows_use_case,
            writer,
            render,
            start,
            kit,
        }
    }
}

impl<U, W, R, I> RunCommandService<U, W, R, I>
where
    U: QueryUseCase,
    W: ReportWriterServicePort,
    R: RenderOutboundPort,
    I: Instruments,
{
    /// Executes `request` once through the pre-wired [`QueryUseCase`].
    ///
    /// # Errors
    ///
    /// Returns [`RunRefusal::Failed`] on execution refusal or failure.
    fn execute(&self, request: RunRequest) -> Result<RunReport, RunRefusal> {
        self.rows_use_case.rows(request).map_err(RunRefusal::Failed)
    }

    /// Executes `request` first (while progress draws cleanly without an open pager), skips
    /// serialization completely under `--quiet`, and otherwise opens the destination stream to
    /// stream rows (`Document::Lines`) or write the buffered JSON document (`Document::Whole`).
    fn deliver(&self, request: RunRequest) -> Outcome {
        let render = &self.render;
        let report = match self.execute(request) {
            Ok(report) => report,
            Err(error) => return render.fail(&error, error.next_action(), Outcome::Error),
        };
        let ended = render
            .write_stream(self.writer.stream_report(&report))
            .map_err(|error| super::schemas::unwritten(&error));
        match super::schemas::delivered(ended) {
            Ok(()) => Outcome::Success,
            Err(error) => render.fail(&error, error.next_action(), Outcome::Error),
        }
    }
}

impl<U, W, R, I> RunCommandServicePort for RunCommandService<U, W, R, I>
where
    U: QueryUseCase,
    W: ReportWriterServicePort,
    R: RenderOutboundPort,
    I: Instruments,
{
    fn run(self, input: RunInput) -> Outcome {
        self.kit.measure(CommandPoint::Run.into(), || {
            match input.checked(self.start.as_ref().to_owned()) {
                Ok(request) => self.deliver(request),
                Err(error) => self
                    .render
                    .fail(&error, error.next_action(), Outcome::Failure),
            }
        })
    }
}

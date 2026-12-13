//! `query run`: parses, checks, composes, calls the service, presents.

use super::schemas::RunSchemaError as RunRefusal;
use crate::outcome::Outcome;
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase;
use ryo_query::inbound::use_cases::rows::types::{RunReport, RunRequest};

/// The arguments of `query run`.
#[derive(Clone, Debug, clap::Args)]
#[command(
    after_help = "Examples:\n  ryo query run --text 'let f = select * from \"function\"; emit f subject file key(span);'\n  ryo query run \\\n    --text 'let f = select * from \"function\"; emit f subject file key(span);' \\\n    --text 'let d = select * from \"package-dependency\"; emit d subject source key(source);'"
)]
pub(crate) struct RunArguments {
    /// The RyoQL text to run. Give it more than once to run several queries over one read of the repository: the answer then starts
    /// with a `rule` column, the query's place among them from 1, and has every query's columns.
    #[arg(long, required = true)]
    pub(super) text: Vec<String>,
    /// The most memory the run may hold, in bytes; zero means what the machine has. The repository's files must fit in it, and the
    /// run stops when the process holds more while it reads them.
    #[arg(long, default_value_t = 0_u64)]
    pub(super) memory_budget: u64,
    /// How many rows are shown; every row is counted.
    #[arg(long, default_value_t = super::schemas::default_limit())]
    pub(super) limit: u64,
}

/// Composed `query run` executor owning its pre-wired [`RowsUseCase`], report writer and selected render adapter.
pub(crate) struct RunExecutor<'a, U, W> {
    /// Pre-wired rows use case constructed once from composition settings and collaborators.
    rows_use_case: U,
    /// The report encoder bound to this invocation.
    writer: W,
    /// Render adapter selected for this invocation.
    // ignore: idiomatic.arch/no-dyn-trait - CLI presentation boundary dispatches runtime-selected Render adapter
    render: &'a dyn crate::output::render::interface::Render,
}

impl<'a, U, W> RunExecutor<'a, U, W> {
    /// Constructs a composed `query run` executor from the use case, report writer and render adapter.
    #[must_use = "invoke execute(), answer(), or deliver() on RunExecutor"]
    pub(crate) fn new(
        rows_use_case: U,
        writer: W,
        // ignore: idiomatic.arch/no-dyn-trait - CLI presentation boundary dispatches runtime-selected Render adapter
        render: &'a dyn crate::output::render::interface::Render,
    ) -> Self {
        Self {
            rows_use_case,
            writer,
            render,
        }
    }
}

impl<U: RowsUseCase, W: crate::output::render::interface::ReportWriter> RunExecutor<'_, U, W> {
    /// Executes `request` once through the pre-wired [`RowsUseCase`].
    ///
    /// # Errors
    ///
    /// Returns [`RunRefusal::Failed`] on execution refusal or failure.
    pub(crate) fn execute(&self, request: RunRequest) -> Result<RunReport, RunRefusal> {
        self.rows_use_case.rows(request).map_err(RunRefusal::Failed)
    }

    /// Buffer a whole document until encoding succeeds, or stream lines directly.
    fn write_finished(
        &self,
        report: &RunReport,
        // ignore: idiomatic.arch/no-dyn-trait - CLI presentation boundary writes to runtime-selected output stream
        out: Box<dyn std::io::Write + Send>,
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

    /// Executes `request` once and writes the finished report to `out` in the render's framing
    /// (`Document::Whole` for JSON, `Document::Lines` for text).
    ///
    /// # Errors
    ///
    /// Returns [`RunRefusal::Failed`] when `rows_use_case` refuses or fails,
    /// or [`RunRefusal::OutputClosed`] / [`RunRefusal::Output`]
    /// when writing to `out` fails.
    #[cfg(test)]
    pub(super) fn answer(
        &self,
        request: RunRequest,
        // ignore: idiomatic.arch/no-dyn-trait - CLI test presentation boundary writes to caller-supplied output sink
        out: Box<dyn std::io::Write + Send>,
    ) -> Result<(), RunRefusal> {
        let report = self.execute(request)?;
        self.write_finished(&report, out)
    }

    /// Executes `request` first (while progress draws cleanly without an open pager), and only
    /// then opens the render's output stream (settling progress and spawning any pager) to print
    /// the finished `RunReport`.
    pub(crate) fn deliver(&self, request: RunRequest) -> Outcome {
        let render = self.render;
        let report = match self.execute(request) {
            Ok(report) => report,
            Err(error) => return render.fail(&error, Outcome::Error),
        };
        let mut ended = Ok(());
        let outcome = render.stream(Outcome::Success, |out| {
            ended = self.write_finished(&report, out);
        });
        match super::schemas::delivered(ended) {
            Ok(()) => outcome,
            Err(error) => render.fail(&error, Outcome::Error),
        }
    }
}

/// Composed `query run` command entry owning its borrowed process edge.
pub(crate) struct RunCommand<'a, I> {
    /// Edge carrying root, skips, worker count, render, registered languages, and kit.
    edge: &'a crate::edge::Edge<I>,
}

impl<'a, I> RunCommand<'a, I> {
    /// Constructs a `query run` command bound to `edge`.
    #[must_use = "invoke run() or answer() on RunCommand"]
    pub(crate) fn new(edge: &'a crate::edge::Edge<I>) -> Self {
        Self { edge }
    }
}

impl<I: instrumentation::Instruments> RunCommand<'_, I> {
    /// Runs `query run`: checks its arguments once through its schemas, composes one
    /// [`RunExecutor`] from [`super::composition::RunSettings`], calls `RowsUseCase::rows` first
    /// (while progress draws cleanly without an open pager), and only then opens the render's
    /// output stream (settling progress and spawning any pager) to print the finished `RunReport`.
    pub(crate) fn run(&self, arguments: &RunArguments) -> Outcome {
        self.edge
            .kit
            .measure(crate::edge::CommandPoint::Run.into(), || {
                self.deliver(arguments)
            })
    }

    /// Execute the validated command and deliver its report to the chosen render.
    fn deliver(&self, arguments: &RunArguments) -> Outcome {
        let render = self.edge.render.as_ref();
        let request = match super::schemas::request(
            self.edge.start.as_ref().to_owned(),
            &arguments.text,
            arguments.limit,
        ) {
            Ok(request) => request,
            Err(error) => return render.fail(&error, Outcome::Failure),
        };
        let settings = super::composition::RunSettings::from_edge(
            self.edge,
            super::schemas::memory(arguments.memory_budget),
        );
        let rows_use_case = match super::composition::build_rows(
            &settings,
            &self.edge.registered,
            self.edge.kit.clone(),
        ) {
            Ok(rows_use_case) => rows_use_case,
            Err(error) => {
                return render.fail(&RunRefusal::Failed(error), Outcome::Error);
            }
        };
        let writer = super::composition::report_writer(render.document(), self.edge.kit.clone());
        RunExecutor::new(rows_use_case, writer, render).deliver(request)
    }

    /// Validates `arguments`, composes one [`RunExecutor`], and writes the answer to `out`.
    ///
    /// # Errors
    ///
    /// Returns [`RunRefusal`] on blank text, composition/execution refusal, or
    /// output write failure.
    #[cfg(test)]
    pub(super) fn answer(
        &self,
        arguments: &RunArguments,
        // ignore: idiomatic.arch/no-dyn-trait - CLI test presentation boundary writes to caller-supplied output sink
        out: Box<dyn std::io::Write + Send>,
    ) -> Result<(), RunRefusal> {
        let request = super::schemas::request(
            self.edge.start.as_ref().to_owned(),
            &arguments.text,
            arguments.limit,
        )?;
        let settings = super::composition::RunSettings::from_edge(
            self.edge,
            super::schemas::memory(arguments.memory_budget),
        );
        let rows_use_case =
            super::composition::build_rows(&settings, &self.edge.registered, self.edge.kit.clone())
                .map_err(RunRefusal::Failed)?;
        let render = self.edge.render.as_ref();
        let writer = super::composition::report_writer(render.document(), self.edge.kit.clone());
        RunExecutor::new(rows_use_case, writer, render).answer(request, out)
    }
}

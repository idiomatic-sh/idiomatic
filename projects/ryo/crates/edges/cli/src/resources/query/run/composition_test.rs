//! One production command, with only the supplied rows workflow changed.
use super::interface::RunCommandServicePort as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::outcome::Outcome;
use crate::output::RowWriter;
use crate::output::progress::ProgressSlot;
use crate::output::render::adapters::quiet::adapter::QuietRender;
use crate::output::render::types::Document;
use instrumentation::recording::Recorder;
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase;
use ryo_query::{Message, RowLimit, RowsError, RunReport, RunRequest};

/// A selected answer for the same checked request.
struct SelectedRows(Result<RunReport, RowsError>);

impl RowsUseCase for SelectedRows {
    fn rows(&self, request: RunRequest) -> Result<RunReport, RowsError> {
        assert_eq!(request.root, std::path::Path::new("project"));
        self.0.clone()
    }
}

/// Inputs supplied by the caller for one execution.
struct Fixture {
    /// The only input replaced between cases.
    operation: SelectedRows,
    /// The command's tabular encoder.
    writer: RowWriter<ryo_relations::CellsService, Recorder>,
    /// The same silent destination for each answer.
    render: QuietRender<Recorder>,
    /// The selected writer records a successful delivery only.
    kit: Recorder,
    /// The checked request.
    request: RunRequest,
}

/// Supply the same request, encoding and destination to both workflows.
fn fixture(answer: Result<RunReport, RowsError>) -> Fixture {
    let kit = Recorder::default();
    Fixture {
        operation: SelectedRows(answer),
        writer: RowWriter::new(ryo_relations::CellsService, Document::Lines, kit.clone()),
        render: QuietRender::new(kit.clone(), ProgressSlot::default()),
        kit,
        request: RunRequest {
            root: "project".into(),
            queries: vec![
                ryo_ryoql::RyoQlQuery::try_from(ryo_ryoql::QueryView::from(
                    r#"let f = select file from "function"; emit f subject "file" key("file");"#,
                ))
                .expect("valid query"),
            ],
            limit: RowLimit::default(),
        },
    }
}

/// Arguments for the real command builder.
type Input = Fixture;
/// Observed exit status.
type Value = Outcome;
/// The command represents refusal as an outcome.
type Failure = instrumentation::recording::RecordingError;

/// Both use cases must control the status delivered by the command.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("uses the supplied workflow"),
        word: Word::Succeeds,
        input: || fixture(Ok(RunReport::default())),
        expect: Expect::Value(Outcome::Success),
    },
    Case {
        name: CaseName("the replacement workflow refuses the same query"),
        word: Word::Succeeds,
        input: || {
            fixture(Err(RowsError::Query {
                reason: Message::from("refused"),
            }))
        },
        expect: Expect::Value(Outcome::Error),
    },
];

/// Call the same build and command as production.
fn subject(input: Input) -> Result<Value, Failure> {
    let command = super::composition::build(input.operation, input.writer, input.render);
    let outcome = command.run(input.request);
    let snapshot = input.kit.snapshot()?;
    let writes = snapshot
        .threads
        .values()
        .filter_map(|thread| thread.points.get("cli.render.rows"))
        .map(|point| point.calls)
        .sum::<u64>();
    assert_eq!(writes, u64::from(outcome == Outcome::Success));
    Ok(outcome)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

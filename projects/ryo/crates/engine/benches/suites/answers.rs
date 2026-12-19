//! Publish a captured file and symbol while retaining the independent source location.
use crate::{corpus, fake_store::Store, prepare, worker};
use instrumentation::Off;
use ryo_engine::answers::interface::{AnswersServicePort, AnswersSessionServicePort as _};
use ryo_engine::answers::types::{
    AbsentWord, AdmittedFiles, AnswerEmit, AnswerPlace, AnswerPlaces, AnswerText, AnswerWord,
    AnswerWordsIndex, NodeOrigin, PublishAnswers, RowKeeping,
};
use ryo_language::author::types::SourcePath;
use ryo_operators::operator_catalog::types::{OperatorCall, ProjectArguments};
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::prepare::types::{
    InputNumber, LogicalNode, LogicalProgram, PlanInput, PlanInputList, PreparedProgram, StepScope,
};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_programs::bind::types::BoundEmit;
use ryo_relations::cells::types::FileId;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, ColumnName, RowCount, RowNumber, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_tree::locate::types::{Line, LineColumn};

/// Publication with an independently prepared input row.
pub(crate) struct AnswersReplay;
impl AnswersReplay {
    /// Select the publisher and table worker for the measured operation.
    pub(crate) fn bind(
        kit: &RecordingKit,
    ) -> (
        impl AnswersServicePort + use<>,
        impl RunServicePort<Store> + use<>,
    ) {
        let clock = kit.at_point("execute.scan.publish");
        (
            ryo_engine::answers::factory::new(clock.clone()),
            worker::runner(Store::default(), clock),
        )
    }
}
/// Fresh request per sample, including the dictionary of retained spellings.
pub(crate) struct Request<A, R> {
    /// Publisher with the recording kit.
    service: A,
    /// Worker seeded with the unpublished relation.
    worker: R,
    /// Retained path and symbol namespaces.
    words: AnswerWordsIndex,
    /// Incoming relation dictionary.
    source: Dictionary,
    /// Prepared program describing the incoming columns.
    plan: PreparedProgram,
    /// Projection and key for the selected answer.
    bound: BoundEmit,
    /// File identity from the capture.
    path: String,
}
impl<A: AnswersServicePort + 'static, R: RunServicePort<Store> + 'static>
    ReplayCase<RecordingKit, (A, R)> for AnswersReplay
{
    const OPERATION: OperationId = OperationId::new("engine.answers.materialized");
    type Prepared = Request<A, R>;
    type Expected = (u64, String, String, [u64; 2]);
    type Output<'a>
        = Result<Self::Expected, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (service, mut worker): (A, R),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        corpus::check_ops(
            capture,
            <Self as ReplayCase<RecordingKit, (A, R)>>::OPERATION,
            1,
        )?;
        let fixture = corpus::decode_capture(capture)?;
        let file = fixture
            .files
            .first()
            .ok_or_else(|| ReplayError::new("no captured file"))?;
        let path = file.path.clone();
        let symbol = fixture.present_word;
        let graph = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
        let mut logical = LogicalProgram::default();
        let shape = Shape::from(vec![
            ShapeColumn {
                name: ColumnName::from("file".to_owned()),
                kind: CellKind::File,
            },
            ShapeColumn {
                name: ColumnName::from("symbol".to_owned()),
                kind: CellKind::Symbol,
            },
        ]);
        let input = PlanInput::Supplied(InputNumber::from(0_usize));
        graph.input(&mut logical, input, shape.clone());
        let call = OperatorCall::Project(ProjectArguments {
            from: 0_usize.into(),
            columns: Shape::as_ref(&shape)
                .iter()
                .map(|col| col.name.clone())
                .collect(),
        });
        let inputs = [input];
        let node = graph.node(
            &mut logical,
            LogicalNode {
                call: &call,
                inputs: PlanInputList(&inputs),
                scope: StepScope::PerFile,
            },
        );
        let dict = worker::dictionaries(Off);
        let mut source = dict.layer(&FrozenDictionary::default());
        let plan = prepare::preparation(worker::dictionaries(Off), Off)
            .prepare(&logical, &[], &mut source)
            .map_err(|err| ReplayError::new(format!("prepare: {err:?}")))?;
        let id = dict.intern(&mut source, TextBytes::from(symbol.as_bytes()));
        let prepared = worker.writes().prepare(&shape);
        let mut writer = worker.writes().write(&prepared, RowCount::from(1_usize));
        writer.row(&[
            CellWord::from(0_u64),
            CellWord::from(u64::from(u32::from(id))),
        ]);
        let table = writer.finish();
        worker.seed(node, table);
        let mut words = AnswerWordsIndex::default();
        // Reserve unrelated spellings so publication must translate both source identifiers.
        let prior_path = service
            .intern_path(&mut words, SourcePath::from("before"))
            .map_err(|error| ReplayError::new(format!("path: {error:?}")))?;
        let prior_symbol = service
            .intern_symbol(&mut words, TextBytes::from(&b"before"[..]))
            .map_err(|error| ReplayError::new(format!("symbol: {error:?}")))?;
        let prior_read = service.read(words.as_ref());
        let expected_before = AnswerWord::Known(AnswerText::from("before".to_owned()));
        if service.path(
            &prior_read,
            CellWord::from(u64::from(u32::from(prior_path))),
        ) != expected_before
            || service.text(
                &prior_read,
                CellWord::from(u64::from(u32::from(prior_symbol))),
            ) != expected_before
        {
            return Err(ReplayError::new(
                "reserved prior path/symbol failed round-trip lookup",
            ));
        }
        let bound = BoundEmit {
            node,
            subject: ColumnNumber::from(0_u32),
            key: Box::new([]),
        };
        Ok(Preparation {
            prepared: Request {
                service,
                worker,
                words,
                source,
                plan,
                bound,
                path: path.clone(),
            },
            expected: (1, path, symbol, [2, 3]),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let Request {
            service,
            worker,
            words,
            source,
            plan,
            bound,
            path,
        } = state;
        let answer = A::Session::<'_, Store, _, _>::from((&*service, worker, &*source))
            .publish(PublishAnswers {
                words,
                plan,
                emit: AnswerEmit {
                    bound,
                    rows: RowKeeping::EveryRow,
                    admitted: AdmittedFiles::Every,
                    origin: NodeOrigin::File(FileId::from(0_u32)),
                },
                absent: AbsentWord::Missing,
                places: AnswerPlaces::Indexed(&[AnswerPlace {
                    line: Line::from(2_u32),
                    column: LineColumn::from(3_u32),
                }]),
                paths: &[SourcePath::from(path.as_str())],
            })
            .map_err(|error| ReplayError::new(format!("publication: {error:?}")))?;
        let read = service.read(words.as_ref());
        let cell = |idx: u32| answer.cell(RowNumber::from(0_u32), ColumnNumber::from(idx));
        let AnswerWord::Known(name) = service.text(&read, cell(1)) else {
            return Err(ReplayError::new("missing spelling"));
        };
        let AnswerWord::Known(file) = service.path(&read, cell(0)) else {
            return Err(ReplayError::new("missing path"));
        };
        Ok((
            u64::try_from(usize::from(answer.rows()))
                .map_err(|error| ReplayError::new(error.to_string()))?,
            file.into(),
            name.into(),
            [u64::from(cell(2)), u64::from(cell(3))],
        ))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let check = |matches: bool| {
            matches
                .then_some(())
                .ok_or_else(|| ReplayError::new(format!("expected {expected:?}, got {actual:?}")))
        };
        checks.check(
            "answer-row",
            check(matches!(&actual,Ok(got) if got.0==expected.0)),
        );
        checks.check(
            "answer-path",
            check(matches!(&actual,Ok(got) if got.1==expected.1)),
        );
        checks.check(
            "answer-symbol",
            check(matches!(&actual,Ok(got) if got.2==expected.2)),
        );
        checks.check(
            "answer-place",
            check(matches!(&actual,Ok(got) if got.3==expected.3)),
        );
    }
}

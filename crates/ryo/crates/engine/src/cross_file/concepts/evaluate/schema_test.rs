//! Unit tests for `publish_emit_answer`.

use super::schema::publish_emit_answer;
use super::types::{MemoAdmissionGate, PublishRequest};
use crate::cross_file::concepts::last_reader::types::WorkScope;
use crate::cross_file::concepts::readiness::types::LocateCache;
use crate::cross_file::concepts::repeats::types::EvaluatedMemo;
use crate::scan::concepts::answers::types::{AbsentWord, AnswerWords, RowKeeping};
use crate::scan::concepts::outcomes::types::{BindingPlace, RuleAnswer};
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_operators::{
    CompareService, InputNumber, KernelsService, LogicalNode, OperatorCall, PlanInput,
    PlanInputList, PlanNodeId, Prepare as _, PrepareService, ProjectArguments, StepScope,
};
use ryo_programs::BoundEmit;
use ryo_store::{ColumnPoolService, Store, Stores};
use ryo_symbols::FrozenDictionary;
use ryo_table::{CellKind, ColumnName, ColumnNumber, Count, Shape, ShapeColumn, WorkerShare};
use ryo_tree::LocateService;

type TestStore = Store<ColumnPoolService<Off>, Off>;

#[test]
fn publish_emit_answer_returns_empty_when_emit_node_is_absent() {
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("file".to_owned()),
        kind: CellKind::File,
    }]);
    let mut logical = ryo_operators::prepare::service::logical_program();
    let src = PlanInput::Supplied(InputNumber::from(0_usize));
    ryo_operators::prepare::service::input(&mut logical, src, shape);
    let call = OperatorCall::Project(ProjectArguments {
        from: 0_usize.into(),
        columns: vec![ColumnName::from("file".to_owned())],
    });
    let inputs = [src];
    let _id = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&inputs),
            scope: StepScope::PerFile,
        },
    );
    let prepare = PrepareService::new(KernelsService::new(CompareService::new(Off), Off), Off);
    let mut words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let plan = prepare.prepare(&logical, &[], &mut words).expect("prepare");
    let emit = BoundEmit {
        node: PlanNodeId::from(0_u32),
        subject: ColumnNumber::from(0_u32),
        key: Box::new([]),
    };
    let file_bytes = FxHashMap::default();
    let req = PublishRequest::<TestStore> {
        plan: &plan,
        emit: &emit,
        rows: RowKeeping::EveryRow,
        admitted_files: &[],
        absent_word: AbsentWord::Missing,
        admit_memo: MemoAdmissionGate::Skip,
        scope: WorkScope {
            binding: BindingPlace(Count::from(0_usize)),
            inventory: Count::from(0_usize),
            files: Count::from(0_usize),
        },
        carried_for_memo: &[],
        project_for_memo: &[],
        hosted_for_memo: &[],
        paths: &[],
        file_bytes: &file_bytes,
    };
    let answer_words = AnswerWords::new();
    let mut locate_cache = LocateCache::new(LocateService::new(Off));
    let mut memo = EvaluatedMemo::<TestStore>::default();
    let answer = publish_emit_answer(
        &mut buffers,
        &req,
        &words,
        &answer_words,
        &mut locate_cache,
        &mut memo,
        &Off,
    )
    .expect("publish");
    assert!(matches!(answer, RuleAnswer::Empty { .. }));
}

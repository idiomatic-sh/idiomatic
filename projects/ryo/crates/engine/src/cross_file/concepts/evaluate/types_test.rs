//! Unit tests for `PublishRequest` construction.

use super::types::{MemoAdmissionGate, PublishRequest};
use crate::cross_file::concepts::joined::types::ShardPaths;
use crate::cross_file::concepts::last_reader::types::WorkScope;
use crate::scan::concepts::answers::types::{AbsentWord, RowKeeping};
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::service_test::fake_store::Store;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_operators::{
    CompareService, InputNumber, KernelsService, LogicalNode, OperatorCall, PlanInput,
    PlanInputList, PlanNodeId, Prepare as _, PrepareService, ProjectArguments, StepScope,
};
use ryo_programs::BoundEmit;
use ryo_symbols::Dictionaries as _;
use ryo_symbols::DictionaryFactory;
use ryo_symbols::FrozenDictionary;
use ryo_table::{CellKind, ColumnName, ColumnNumber, Count, Shape, ShapeColumn};

type TestStore = Store;

#[test]
fn publish_request_holds_bound_emit_and_scope() {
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
    let mut dict = DictionaryFactory::new(Off).layer(&FrozenDictionary::default());
    let plan = prepare.prepare(&logical, &[], &mut dict).expect("prepare");
    let emit = BoundEmit {
        node: PlanNodeId::from(0_u32),
        subject: ColumnNumber::from(0_u32),
        key: Box::new([]),
    };
    let file_sources = FxHashMap::default();
    let answer_words = crate::scan::concepts::answers::types::AnswerWords::new();
    let empty_path_ids = FxHashMap::default();
    let shard_paths = ShardPaths::borrowing(&[], &empty_path_ids);
    let req = PublishRequest::<TestStore, Off> {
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
        paths: &shard_paths,
        file_sources: &file_sources,
        words: &dict,
        answer_words: &answer_words,
    };
    assert_eq!(req.admit_memo, MemoAdmissionGate::Skip);
}

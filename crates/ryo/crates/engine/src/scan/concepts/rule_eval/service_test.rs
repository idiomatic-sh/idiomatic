//! Unit tests for `rule_eval::service` (`EvalServices`, `NodeRunTarget`, B6 restriction, typed errors).

use super::schema::NodeEvalContext;
use super::service::{EvalServices, LentFile, NodeRunTarget, run_node_with_optional_restriction};
use crate::scan::concepts::answers::types::{AbsentWord, AnswerWords};
use crate::scan::concepts::crossing_origins::service::CrossingRegistry;
use crate::scan::concepts::file_inputs::types::{FileFactCache, WordSlice};
use crate::scan::concepts::file_relations::types::{ExtentBounds, WordTranslationCache};
use crate::scan::concepts::file_visit::types::{GroupWorkerState, PreparedGroup};
use crate::scan::concepts::outcomes::types::PartialRead;
use crate::scan::errors::{FileRefusal, PartialCause, ProviderFault};
use crate::scan::types::FileBytes;
use crate::screen::types::{ScreenScratch, Screens};
use instrumentation::Off;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{FactSource, FillCompleteness, SourcePath};
use ryo_operators::{
    AntijoinArguments, CompareService, KernelsService, LogicalNode, NodeTable, OperatorCall,
    PlanInput, PlanInputList, PlanNodeId, Prepare as _, PrepareService, PreparedProgram,
    RelationInput, RunService, StepScope, StopsService,
};
use ryo_programs::InputSource;
use ryo_relations::{Catalog as _, CatalogService, FileId, LanguageName, Missing, RelationName};
use ryo_store::{ColumnPoolService, Store, Stores};
use ryo_symbols::FrozenDictionary;
use ryo_table::{
    CellKind, CellWord, ColumnName, Count, RowCount, Shape, ShapeColumn, StoreFactory as _,
    StoredRead as _, TableWrite as _, WorkerShare,
};
use ryo_tree::{FileTree, Presence};
use std::collections::BTreeMap;

type TestStore = Store<ColumnPoolService<Off>, Off>;

#[test]
fn eval_services_and_node_run_target_are_copy() {
    let pass = 1_u8;
    let runner = 2_u8;
    let instruments = 3_u8;
    let services = EvalServices {
        pass: &pass,
        runner: &runner,
        catalog: &CatalogService,
        instruments: &instruments,
    };
    let copied = services;
    assert_eq!(*copied.pass, 1_u8);
    assert_eq!(*copied.runner, 2_u8);

    let plan = PreparedProgram::default();
    let target = NodeRunTarget {
        runner: &runner,
        catalog: &CatalogService,
        plan: &plan,
        node: PlanNodeId::from(0_u32),
    };
    let target_copy = target;
    assert_eq!(target_copy.node, PlanNodeId::from(0_u32));
}

fn prepare_antijoin_plan() -> (PreparedProgram, PlanNodeId) {
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("file".to_owned()),
        kind: CellKind::File,
    }]);
    let mut logical = ryo_operators::prepare::service::logical_program();
    ryo_operators::prepare::service::input(
        &mut logical,
        PlanInput::Relation(0_u32.into()),
        shape.clone(),
    );
    ryo_operators::prepare::service::input(&mut logical, PlanInput::Relation(1_u32.into()), shape);
    let left_call = OperatorCall::Base(RelationInput::from(0_u32));
    let right_call = OperatorCall::Base(RelationInput::from(1_u32));
    let left_in = [PlanInput::Relation(0_u32.into())];
    let right_in = [PlanInput::Relation(1_u32.into())];
    let left = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &left_call,
            inputs: PlanInputList(&left_in),
            scope: StepScope::PerFile,
        },
    );
    let right = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &right_call,
            inputs: PlanInputList(&right_in),
            scope: StepScope::PerFile,
        },
    );
    let anti_call = OperatorCall::Antijoin(AntijoinArguments {
        left: 0_usize.into(),
        right: 1_usize.into(),
        left_on: vec![ColumnName::from("file".to_owned())],
        right_on: vec![ColumnName::from("file".to_owned())],
    });
    let anti_in = [PlanInput::Node(left), PlanInput::Node(right)];
    let anti = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &anti_call,
            inputs: PlanInputList(&anti_in),
            scope: StepScope::PerFile,
        },
    );
    let kernels = KernelsService::new(CompareService::new(Off), Off);
    let prepare = PrepareService::new(kernels, Off);
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let plan = prepare.prepare(&logical, &[], &mut dict).expect("prepare");
    (plan, anti)
}

#[expect(
    clippy::too_many_lines,
    reason = "Regression test verifies complete Antijoin output, restricted withholding on partial right read, and typed ProviderFault preservation."
)]
#[test]
fn b6_antijoin_over_partial_right_read_withholds_uncertain_findings() {
    let (plan, anti_node) = prepare_antijoin_plan();
    let left_name = RelationName::from("left_rel".to_owned());
    let right_name = RelationName::from("right_rel".to_owned());
    let bound = ryo_programs::bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::service::step_nodes(BTreeMap::new()),
        vec![
            InputSource::Named(left_name.clone()),
            InputSource::Named(right_name.clone()),
        ],
        Vec::new(),
    );
    let group = PreparedGroup {
        bound,
        screens: Screens::empty(),
        dictionary: FrozenDictionary::default(),
        absent: AbsentWord::Missing,
        reserved_ids: Box::new([]),
        kind_words: WordSlice::default(),
        fixed_field_words: WordSlice::default(),
        text_kinds: Box::new([]),
        place_to_binding: FxHashMap::default(),
        refusals: FxHashMap::default(),
        cut_places: FxHashSet::default(),
        crossings: CrossingRegistry::default(),
        requirement_bindings: Count::from(0_usize),
        requirement_programs: Count::from(0_usize),
    };
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let reader_store = factory.worker(WorkerShare(Count::from(1_usize)));
    let mut worker_group = GroupWorkerState::<TestStore> {
        buffers: ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize))),
        dictionary: ryo_symbols::intern::service::layer(&FrozenDictionary::default()),
        fact_cache: FileFactCache::new(
            Count::from(CatalogService.all().len()),
            FillCompleteness::Complete,
        ),
        file_word_cache: WordTranslationCache::default(),
        named_word_cache: WordTranslationCache::default(),
        reserved: ryo_table::table::service::reserved_words(CellWord::from(0_u64)),
        answer_words: AnswerWords::new(),
        screen_scratch: ScreenScratch::default(),
    };
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("file".to_owned()),
        kind: CellKind::File,
    }]);
    let prepared = ryo_operators::run::service::prepare(&mut worker_group.buffers, &shape);
    let mut left_w = ryo_operators::run::service::write(
        &mut worker_group.buffers,
        &prepared,
        RowCount::from(1_usize),
    );
    left_w.row(&[CellWord::from(0_u64)]);
    let left_tbl = left_w.finish();
    let right_tbl = ryo_operators::run::service::write(
        &mut worker_group.buffers,
        &prepared,
        RowCount::from(0_usize),
    )
    .finish();

    let mut named_tables = FxHashMap::default();
    let _old_l = named_tables.insert(left_name, left_tbl);
    let _old_r = named_tables.insert(right_name.clone(), right_tbl);
    let named_errors = FxHashMap::default();
    let hosted = FxHashMap::default();
    let project_tables = FxHashMap::default();
    let tree = FileTree::default();
    let lang = LanguageName::from("test".to_owned());
    let paths = [SourcePath::from("a.src")];
    let eval_ctx = NodeEvalContext {
        file: FileId::from(0_u32),
        path: paths[0],
        source_bytes: FileBytes::from(&b""[..]),
        tree: &tree,
        bounds: ExtentBounds {
            home: FileId::from(0_u32),
            elements: Count::from(0_usize),
            bytes: Count::from(0_usize),
        },
        language_name: &lang,
        walk: None,
        group: &group,
        reader_store: &reader_store,
        hosted: &hosted,
        named_tables: &named_tables,
        named_errors: &named_errors,
        project_tables: &project_tables,
        syntax_rejected: Presence::Absent,
        paths: &paths,
    };
    let kernels = KernelsService::new(CompareService::new(Off), Off);
    let runner = RunService::new(kernels, StopsService::new(Off), Off);
    let target = NodeRunTarget {
        runner: &runner,
        catalog: &CatalogService,
        plan: &plan,
        node: anti_node,
    };
    let mut lent: Option<LentFile<'_, dyn FactSource>> = None;

    // 1) Complete right input: Antijoin produces 1 row.
    let mut no_partials = Vec::new();
    let complete_rows = run_node_with_optional_restriction(
        target,
        &mut no_partials,
        &eval_ctx,
        &mut worker_group,
        &mut lent,
        |bufs, _, _| match ryo_operators::run::service::table(bufs, anti_node) {
            NodeTable::Materialized(tbl) => {
                usize::from(ryo_operators::run::service::read(bufs, &tbl).rows())
            }
            NodeTable::Absent | NodeTable::Empty => 0_usize,
        },
    )
    .expect("complete antijoin ok");
    assert_eq!(complete_rows, 1_usize);

    // 2) Partial right input: restrict_uncertain runs in restricted frame and withholds the row!
    let mut with_partial = vec![PartialRead::named(
        right_name,
        PartialCause::from("right partial".to_owned()),
        Missing::Any,
    )];
    let restricted_rows = run_node_with_optional_restriction(
        target,
        &mut with_partial,
        &eval_ctx,
        &mut worker_group,
        &mut lent,
        |bufs, _, _| match ryo_operators::run::service::table(bufs, anti_node) {
            NodeTable::Materialized(tbl) => {
                usize::from(ryo_operators::run::service::read(bufs, &tbl).rows())
            }
            NodeTable::Absent | NodeTable::Empty => 0_usize,
        },
    )
    .expect("restricted antijoin ok");
    assert_eq!(
        restricted_rows, 0_usize,
        "restrict_uncertain must withhold uncertain Antijoin rows over a partial right input"
    );

    // 3) Typed ProviderFault refusal is preserved across OperatorFault (not flattened to string).
    let mut provider_errors = FxHashMap::default();
    let bad_rel = RelationName::from("left_rel".to_owned());
    let expected = FileRefusal::Provider {
        language: lang.clone(),
        relation: bad_rel.clone(),
        fault: ProviderFault::FileNotVisited,
    };
    let _old = provider_errors.insert(bad_rel, expected.clone());
    let err_ctx = NodeEvalContext {
        named_errors: &provider_errors,
        ..eval_ctx
    };
    ryo_operators::run::service::ended(&mut worker_group.buffers);
    let err = run_node_with_optional_restriction(
        target,
        &mut Vec::new(),
        &err_ctx,
        &mut worker_group,
        &mut lent,
        |_, _, _| (),
    )
    .expect_err("expected typed provider refusal");
    assert_eq!(err, expected);
}

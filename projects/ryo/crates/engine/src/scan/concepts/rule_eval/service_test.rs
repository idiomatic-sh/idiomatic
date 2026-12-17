//! Unit tests for `RuleEvalService`, `locate_answer_rows`, `build_incomplete_reads`, B6
//! restriction, and typed error preservation.
use super::interface::{NodeFactoryServicePort, NodeWorkerServicePort as _, RuleEvalServicePort};
use super::service;
use super::service::RuleEvalService;
use super::types::{LentFile, NodeEvalContext};
use crate::answers::types::{AnswerPlace, AnswerWords};
use crate::completeness::interface::{
    CompletenessServicePort, RestrictionServicePort, SessionServicePort,
};
use crate::completeness::service_test::classified;
use crate::completeness::types::{IncompleteRead, IncompleteScope, NamedPartial};
use crate::scan::concepts::catalog_snapshot::types::CatalogView;
use crate::scan::concepts::crossing_origins::types::CrossingRegistry;
use crate::scan::concepts::fact_access::service_test::RefusingFile;
use crate::scan::concepts::file_inputs::interface::FileInputsServicePort;
use crate::scan::concepts::file_inputs::types::{FileFactCache, WordSlice};
use crate::scan::concepts::file_relations::types::{
    ExtentBounds, LanguageWalkSnapshot, NamedEntry, WordTranslationCache,
};
use crate::scan::concepts::file_visit::types::{
    GroupWorkerState, PreparedGroup, ReleaseSchedule, UpfrontRelationIndex,
};
use crate::scan::errors::{FileRefusal, PartialCause, ProviderFault};
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{AbsentWord, FileBytes, FileLanguage, PartialRead};
use crate::screen::types::{ScreenScratch, Screens};
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, Off};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_operators::completeness::interface::CompletenessServicePort as OperatorCompleteness;
use ryo_operators::completeness::types::AbsenceSensitivity;
use ryo_operators::file_resources::interface::FileResourcesServicePort;
use ryo_operators::file_run::interface::FileSessionServicePort;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_operators::operator_catalog::types::{AntijoinArguments, OperatorCall, OperatorName};
use ryo_operators::plan_inputs::interface::PlanInputsServicePort;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::prepare::types::{
    LogicalNode, LogicalProgram, PlanInput, PlanInputList, PreparedNode, PreparedProgram, StepScope,
};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::NodeTable;
use ryo_operators::steps::types::{PlanNodeId, RelationInput};
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_plan::lower::types::{BindingNumber, StepNodes};
use ryo_programs::bind::types::{BoundParts, BoundPlanView, BoundPrograms, InputSource};
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::{LanguageName, RelationName};
use ryo_relations::row_writer::types::Missing;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{
    ByteSpan, CellKind, CellWord, ColumnName, Count, RowCount, ShapeColumn,
};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::locate::interface::LocateServicePort;
use ryo_tree::locate::types::{Line, LineColumn, Place, PlaceBytes};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::Presence;
use ryo_tree::trees::interface::TreesServicePort;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

type TestStore = Store;

fn test_file_inputs(kit: impl Instruments) -> impl FileInputsServicePort + Clone + Send + Sync {
    crate::scan::concepts::file_inputs::factory::new(
        crate::scan::concepts::file_relations::factory::new(
            crate::scan::service_test::dictionaries(kit.clone()),
            crate::scan::service_test::fake_store::table(kit.clone()),
            kit.clone(),
        ),
        crate::scan::service_test::trees(kit.clone())
            .lookup()
            .clone(),
        kit,
    )
}

fn node_eval<'a, 'f, Nodes, F, Loc, I, Exec>(
    factory: &'a Nodes,
    ctx: &'a NodeEvalContext<'a, TestStore>,
    worker_group: &'a mut GroupWorkerState<TestStore, Exec>,
    lent: &'a mut Option<LentFile<'f, F>>,
    locate: &'a mut Loc,
) -> impl RuleEvalServicePort<TestStore> + 'a
where
    Nodes: NodeFactoryServicePort<TestStore, I> + 'a,
    I: 'f,
    F: FactAccess + 'f,
    Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace + 'a,
    Exec: RunServicePort<TestStore> + 'a,
    'f: 'a,
{
    Nodes::Worker::new(factory, ctx, worker_group, lent, locate)
}

fn locate_test_span(
    locator: &mut impl LocateServicePort,
    raw: &[u8],
    span: ByteSpan,
) -> AnswerPlace {
    let end = usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX);
    if end <= raw.len()
        && let Place::At { line, column } = locator.place_of(PlaceBytes::from(raw), span.start)
    {
        return AnswerPlace { line, column };
    }
    AnswerPlace {
        line: Line::from(0_u32),
        column: LineColumn::from(0_u32),
    }
}

#[test]
fn locate_answer_rows_resolves_span_and_node_columns() {
    let factory = Store::default();
    let mut buffers =
        crate::scan::service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("span".to_owned()),
            kind: CellKind::Span,
        },
        ShapeColumn {
            name: ColumnName::from("node".to_owned()),
            kind: CellKind::Node,
        },
    ]);
    let prepared = buffers.writes().prepare(&shape);
    let mut writer = buffers.writes().write(&prepared, RowCount::from(1_usize));
    writer.row(&[
        CellWord::from((2_u64 << 32_u32) | 4_u64),
        CellWord::from(0_u64),
    ]);
    let table = writer.finish();
    let mut tree = TreesServicePort::empty(&crate::scan::service_test::trees(Off));
    {
        let sink = tree.writer(Count::from(4_usize));
        sink.enter_node(1_u16.into(), 0_u16.into(), 0_u32.into());
        sink.leave_node(4_u32.into());
        let _fin = sink.finished();
    }
    let mut locator = crate::scan::service_test::trees(Off).locate();
    let places = service::locate_answer_rows(&mut buffers, &table, &shape, tree.as_ref(), |span| {
        locate_test_span(&mut locator, b"a\nbc", span)
    });
    assert_eq!(places.len(), 1_usize);
    assert_eq!(places[0].line, Line::from(2_u32));
    assert_eq!(places[0].column, LineColumn::from(1_u32));
}

#[test]
fn build_incomplete_reads_matches_exact_catalog_relation_and_syntax_tree() {
    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let catalog = crate::scan::service_test::catalog(Off);
    let [rel_left, rel_right, ..] = *catalog.all() else {
        panic!("expected at least two catalog relations");
    };
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("file".to_owned()),
        kind: CellKind::File,
    }]);
    let graph = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    let in_l = PlanInput::Catalog {
        input: RelationInput::from(0_u32),
        relation: rel_left,
        slot: catalog.number_of(rel_left),
    };
    let in_r = PlanInput::Catalog {
        input: RelationInput::from(1_u32),
        relation: rel_right,
        slot: catalog.number_of(rel_right),
    };
    graph.input(&mut logical, in_l, shape.clone());
    graph.input(&mut logical, in_r, shape);
    let left_call = OperatorCall::Base(RelationInput::from(0_u32));
    let right_call = OperatorCall::Base(RelationInput::from(1_u32));
    let left_arr = [in_l];
    let right_arr = [in_r];
    let left = graph.node(
        &mut logical,
        LogicalNode {
            call: &left_call,
            inputs: PlanInputList(&left_arr),
            scope: StepScope::PerFile,
        },
    );
    let right = graph.node(
        &mut logical,
        LogicalNode {
            call: &right_call,
            inputs: PlanInputList(&right_arr),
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
    let anti = graph.node(
        &mut logical,
        LogicalNode {
            call: &anti_call,
            inputs: PlanInputList(&anti_in),
            scope: StepScope::PerFile,
        },
    );
    let prepare = crate::scan::service_test::test_prepare();
    let mut dict = crate::scan::service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    let plan = prepare.prepare(&logical, &[], &mut dict).expect("prepare");

    let file = FileId::from(4_u32);
    let partials = [PartialRead::catalog(
        rel_right,
        PartialCause::from("partial right".to_owned()),
        Missing::Any,
    )];
    let eval_svc = RuleEvalService::new(
        crate::answers::factory::new(Off),
        crate::completeness::factory::new(Off),
        crate::scan::service_test::test_catalog(),
        test_file_inputs(Off),
        Off,
    );
    let built =
        eval_svc.build_incomplete_reads(&plan, anti, &snapshot, file, Presence::Absent, &partials);
    assert_eq!(built.len(), 1_usize);
    assert_eq!(built[0].input, right);
    assert_ne!(built[0].input, left);
    assert_eq!(built[0].scope, IncompleteScope::File(file));
}

fn prepare_antijoin_plan(right_input: PlanInput<'_>) -> (PreparedProgram, PlanNodeId) {
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("file".to_owned()),
        kind: CellKind::File,
    }]);
    let graph = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    graph.input(
        &mut logical,
        PlanInput::Relation(0_u32.into()),
        shape.clone(),
    );
    let right_shape = if let PlanInput::Catalog { relation, .. } = right_input {
        CatalogView::from((
            &crate::scan::concepts::catalog_snapshot::service_test::snapshot(),
            relation,
        ))
        .shape
        .expect("catalog source shape")
        .clone()
    } else {
        shape
    };
    graph.input(&mut logical, right_input, right_shape);
    let left_call = OperatorCall::Base(RelationInput::from(0_u32));
    let right_call = OperatorCall::Base(RelationInput::from(1_u32));
    let left_in = [PlanInput::Relation(0_u32.into())];
    let right_in = [right_input];
    let left = graph.node(
        &mut logical,
        LogicalNode {
            call: &left_call,
            inputs: PlanInputList(&left_in),
            scope: StepScope::PerFile,
        },
    );
    let right = graph.node(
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
    let anti = graph.node(
        &mut logical,
        LogicalNode {
            call: &anti_call,
            inputs: PlanInputList(&anti_in),
            scope: StepScope::PerFile,
        },
    );
    let prepare = crate::scan::service_test::test_prepare();
    let mut dict = crate::scan::service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    let plan = prepare.prepare(&logical, &[], &mut dict).expect("prepare");
    (plan, anti)
}

fn antijoin_group(bound: BoundPrograms, walk: &LanguageWalkSnapshot) -> PreparedGroup {
    PreparedGroup {
        bound,
        screens: Screens::empty(),
        dictionary: FrozenDictionary::default(),
        absent: AbsentWord::Missing,
        reserved_ids: Box::new([]),
        reserved: crate::scan::service_test::fake_store::table(Off)
            .reserved_words(CellWord::from(0_u64)),
        kind_words: WordSlice::default(),
        fixed_field_words: WordSlice::default(),
        text_kinds: Box::new([]),
        walk: walk.clone(),
        place_to_binding: FxHashMap::default(),
        refusals: FxHashMap::default(),
        cut_places: FxHashSet::default(),
        crossings: CrossingRegistry::default(),
        upfront_index: UpfrontRelationIndex::default(),
        release_schedule: ReleaseSchedule::default(),
        requirement_bindings: Count::from(0_usize),
        requirement_programs: Count::from(0_usize),
    }
}

fn with_antijoin<Exec: RunServicePort<TestStore>>(
    make_worker: impl FnOnce(TestStore) -> Exec,
    right_input: PlanInput<'_>,
    right_source: InputSource,
    language: FileLanguage,
    check: impl FnOnce(
        NodeEvalContext<'_, TestStore>,
        &mut GroupWorkerState<TestStore, Exec>,
        PlanNodeId,
    ),
) {
    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let walk = LanguageWalkSnapshot::default();
    let (plan, anti_node) = prepare_antijoin_plan(right_input);
    let left_name = RelationName::from("left_rel".to_owned());
    let right_name = RelationName::from("right_rel".to_owned());
    let bound = BoundPrograms::from(BoundParts {
        plan,
        nodes: StepNodes::from(BTreeMap::new()),
        inputs: vec![InputSource::Named(left_name.clone()), right_source],
        bindings: Vec::new(),
    });
    let group = antijoin_group(bound, &walk);
    let factory = Store::default();
    let reader_store = factory.worker(WorkerShare(Count::from(1_usize)));
    let mut worker_group = GroupWorkerState {
        buffers: make_worker(factory.worker(WorkerShare(Count::from(1_usize)))),
        dictionary: crate::scan::service_test::dictionaries(Off)
            .layer(&FrozenDictionary::default()),
        fact_cache: FileFactCache::from(Count::from(
            crate::scan::service_test::catalog(Off).all().len(),
        )),
        file_word_cache: WordTranslationCache::default(),
        named_word_cache: WordTranslationCache::default(),
        reserved: crate::scan::service_test::fake_store::table(Off)
            .reserved_words(CellWord::from(0_u64)),
        answer_words: AnswerWords::default(),
        screen_scratch: ScreenScratch::default(),
        lines_interned: Presence::Absent,
    };
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("file".to_owned()),
        kind: CellKind::File,
    }]);
    let prepared = worker_group.buffers.writes().prepare(&shape);
    let mut left_w = worker_group
        .buffers
        .writes()
        .write(&prepared, RowCount::from(1_usize));
    left_w.row(&[CellWord::from(0_u64)]);
    let left_tbl = left_w.finish();
    let right_tbl = worker_group
        .buffers
        .writes()
        .write(&prepared, RowCount::from(0_usize))
        .finish();

    let named_tables = vec![
        NamedEntry {
            relation: left_name,
            value: left_tbl,
        },
        NamedEntry {
            relation: right_name,
            value: right_tbl,
        },
    ];
    let hosted = BTreeMap::new();
    let tree = TreesServicePort::empty(&crate::scan::service_test::trees(Off));
    let lang = LanguageName::from("test".to_owned());
    let paths = [SourcePath::from("a.src")];
    let eval_ctx = NodeEvalContext {
        file: FileId::from(0_u32),
        path: paths[0],
        source_bytes: FileBytes::from(&b""[..]),
        tree: tree.as_ref(),
        bounds: ExtentBounds {
            home: FileId::from(0_u32),
            elements: Count::from(0_usize),
            bytes: Count::from(0_usize),
        },
        language_name: &lang,
        walk: &walk,
        catalog: &snapshot,
        group: &group,
        reader_store: &reader_store,
        hosted: &hosted,
        binding_hosted: &[],
        named_tables: &named_tables,
        named_errors: &[],
        project_tables: &[],
        syntax_rejected: Presence::Absent,
        paths: &paths,
        file_language: language,
    };

    check(eval_ctx, &mut worker_group, anti_node);
}

/// Observe the negative input seen by a policy without supplying any operator lookup.
struct RecordingPolicy<'p, P> {
    selected: P,
    withheld_inputs: &'p AtomicUsize,
}

impl<P> OperatorCompleteness for RecordingPolicy<'_, P>
where
    P: OperatorCompleteness,
{
    fn sensitivity_of(&self, name: OperatorName) -> AbsenceSensitivity {
        let decision = self.selected.sensitivity_of(name);
        if matches!(decision, AbsenceSensitivity::WithholdInput(_)) {
            let _prior = self.withheld_inputs.fetch_add(1, Ordering::Relaxed);
        }
        decision
    }
}

#[test]
fn missing_claimed_provider_discovers_partial_during_antijoin_and_discards_complete_memo() {
    let relation = Relation::Function;
    with_antijoin(
        crate::scan::service_test::worker,
        PlanInput::Catalog {
            input: RelationInput::from(1_u32),
            relation,
            slot: crate::scan::service_test::catalog(Off).number_of(relation),
        },
        InputSource::Filled(relation),
        FileLanguage::Claimed(LanguageNumber::from(0_u32)),
        |ctx, worker, node| {
            let trees = crate::scan::service_test::trees(Off);
            let withheld_inputs = AtomicUsize::new(0);
            let selected = crate::completeness::factory::new(Off);
            let eval = super::factory::new::<TestStore, _>(
                crate::answers::factory::new(Off),
                classified(RecordingPolicy {
                    selected,
                    withheld_inputs: &withheld_inputs,
                }),
                crate::scan::service_test::test_catalog(),
                test_file_inputs(Off),
                Off,
            );
            let mut lent: Option<LentFile<'_, RefusingFile>> = None;
            let mut locator = trees.locate();
            let mut locate =
                |span, source: FileBytes<'_>| locate_test_span(&mut locator, source.into(), span);
            let mut partials = Vec::new();
            assert_eq!(Count::from(&worker.fact_cache), Count::from(0_usize));
            let rows = node_eval(&eval, &ctx, worker, &mut lent, &mut locate)
                .evaluate_cut_step(node, &mut partials)
                .expect("retry under restriction")
                .map_or(0_usize, |cut| usize::from(cut.rows));
            assert_eq!(
                rows, 0,
                "an unavailable right input cannot prove the left row is unmatched"
            );
            assert_eq!(withheld_inputs.load(Ordering::Relaxed), 1);
            assert_eq!(partials.len(), 1);
            assert_eq!(partials[0].catalog_relation(), Some(relation));
            assert!(matches!(worker.buffers.table(node), NodeTable::Absent));
        },
    );
}

/// Deliberately treat even a negative operation as monotonic to isolate lookup from policy.
struct PermissivePolicy<'p> {
    bases: &'p AtomicUsize,
    negatives: &'p AtomicUsize,
}

impl OperatorCompleteness for PermissivePolicy<'_> {
    fn sensitivity_of(&self, name: OperatorName) -> AbsenceSensitivity {
        let visits = if name == OperatorName::Base {
            self.bases
        } else {
            assert_eq!(name, OperatorName::Antijoin);
            self.negatives
        };
        let _previous = visits.fetch_add(1, Ordering::Relaxed);
        AbsenceSensitivity::Monotonic
    }
}

#[test]
fn replacing_the_policy_changes_withholding_but_preserves_partial_base_discovery() {
    with_antijoin(
        crate::scan::service_test::worker,
        PlanInput::Relation(1_u32.into()),
        InputSource::Named(RelationName::from("right_rel".to_owned())),
        FileLanguage::Unclaimed,
        |ctx, worker, node| {
            let trees = crate::scan::service_test::trees(Off);
            let bases = AtomicUsize::new(0);
            let negatives = AtomicUsize::new(0);
            let eval = RuleEvalService::new(
                crate::answers::factory::new(Off),
                classified(PermissivePolicy {
                    bases: &bases,
                    negatives: &negatives,
                }),
                crate::scan::service_test::test_catalog(),
                test_file_inputs(Off),
                Off,
            );
            let mut partials = vec![PartialRead::named(
                RelationName::from("right_rel".to_owned()),
                PartialCause::from("right partial".to_owned()),
                Missing::Any,
            )];
            let plan = BoundPlanView::from(&ctx.group.bound).0;
            let reads = eval.build_incomplete_reads(
                plan,
                node,
                ctx.catalog,
                ctx.file,
                Presence::Absent,
                &partials,
            );
            let inputs = PreparedNode::from((plan, node)).inputs;
            assert_eq!(inputs.len(), 2);
            assert_eq!(reads.len(), 2);
            for input in inputs {
                assert!(
                    reads.iter().any(|read| read.input == *input
                        && read.scope == IncompleteScope::File(ctx.file))
                );
            }
            assert_eq!(bases.load(Ordering::Relaxed), 0);
            assert_eq!(negatives.load(Ordering::Relaxed), 0);
            let mut lent: Option<LentFile<'_, RefusingFile>> = None;
            let mut locator = trees.locate();
            let mut locate =
                |span, source: FileBytes<'_>| locate_test_span(&mut locator, source.into(), span);
            let rows = node_eval(&eval, &ctx, worker, &mut lent, &mut locate)
                .evaluate_cut_step(node, &mut partials)
                .expect("permissive antijoin")
                .map_or(0_usize, |cut| usize::from(cut.rows));
            assert_eq!(rows, 1);
            assert_eq!(bases.load(Ordering::Relaxed), 2);
            assert_eq!(negatives.load(Ordering::Relaxed), 1);
        },
    );
}

#[test]
fn b6_antijoin_over_partial_right_read_withholds_uncertain_findings() {
    with_antijoin(
        crate::scan::service_test::worker,
        PlanInput::Relation(1_u32.into()),
        InputSource::Named(RelationName::from("right_rel".to_owned())),
        FileLanguage::Unclaimed,
        |eval_ctx, worker_group, anti_node| {
            let right_name = RelationName::from("right_rel".to_owned());
            let lang = eval_ctx.language_name;
            let trees = crate::scan::service_test::trees(Off);
            let eval_svc = super::factory::new::<TestStore, _>(
                crate::answers::factory::new(Off),
                crate::completeness::factory::new(Off),
                crate::scan::service_test::test_catalog(),
                test_file_inputs(Off),
                Off,
            );
            let mut lent: Option<LentFile<'_, RefusingFile>> = None;

            // 1) Complete right input: Antijoin produces 1 row.
            let mut no_partials = Vec::new();
            let mut locator = trees.locate();
            let mut locate =
                |span, source: FileBytes<'_>| locate_test_span(&mut locator, source.into(), span);
            let complete_rows =
                node_eval(&eval_svc, &eval_ctx, worker_group, &mut lent, &mut locate)
                    .evaluate_cut_step(anti_node, &mut no_partials)
                    .expect("complete antijoin ok")
                    .expect("complete antijoin materialized");
            assert_eq!(usize::from(complete_rows.rows), 1_usize);
            assert_eq!(no_partials, []);

            // 2) Partial right input: restrict_uncertain runs in restricted frame and withholds the row!
            let mut with_partial = vec![PartialRead::named(
                right_name,
                PartialCause::from("right partial".to_owned()),
                Missing::Any,
            )];
            let restricted_rows =
                node_eval(&eval_svc, &eval_ctx, worker_group, &mut lent, &mut locate)
                    .evaluate_cut_step(anti_node, &mut with_partial)
                    .expect("restricted antijoin ok")
                    .map_or(0_usize, |cut| usize::from(cut.rows));
            assert_eq!(
                restricted_rows, 0_usize,
                "restrict_uncertain must withhold uncertain Antijoin rows over a partial right input"
            );

            // The restricted result must never overwrite the complete memoized answer.
            let restored = worker_group.buffers.table(anti_node);
            let NodeTable::Materialized(original) = restored else {
                panic!("complete antijoin table lost when leaving the restricted frame");
            };
            assert_eq!(
                worker_group.buffers.as_ref().read(&original).rows(),
                RowCount::from(1_usize)
            );

            // 3) Typed ProviderFault refusal is preserved across OperatorFault (not flattened to string).
            let bad_rel = RelationName::from("left_rel".to_owned());
            let expected = FileRefusal::Provider {
                language: lang.clone(),
                relation: bad_rel.clone(),
                fault: ProviderFault::FileNotVisited,
            };
            let provider_errors = vec![NamedEntry {
                relation: bad_rel,
                value: expected.clone(),
            }];
            let err_ctx = NodeEvalContext {
                named_errors: &provider_errors,
                ..eval_ctx
            };
            worker_group.buffers.ended();
            let err = node_eval(&eval_svc, &err_ctx, worker_group, &mut lent, &mut locate)
                .evaluate_cut_step(anti_node, &mut Vec::new())
                .map(|_| ())
                .expect_err("expected typed provider refusal");
            assert_eq!(err, expected);
        },
    );
}

#[test]
fn no_emit_table_records_its_outcome_without_starting_another_clock() {
    let kit = Recorder::default();
    let eval = RuleEvalService::new(
        crate::answers::factory::new(kit.clone()),
        crate::completeness::factory::new(Off),
        crate::scan::service_test::test_catalog(),
        test_file_inputs(kit.clone()),
        kit.clone(),
    );
    assert_eq!(eval.emit_table::<u32>(NodeTable::Absent), None);
    assert_eq!(eval.emit_table::<u32>(NodeTable::Empty), None);
    assert_eq!(eval.emit_table(NodeTable::Materialized(17_u32)), Some(17));
    let snapshot = kit.snapshot().expect("balanced");
    let points = &snapshot
        .threads
        .values()
        .next()
        .expect("this thread")
        .points;
    assert_eq!(points.len(), 1);
    let location = points.get("execute.rule.locate").expect("location outcome");
    assert_eq!(location.calls, 0);
    assert_eq!(location.outcomes.get("no_table"), Some(&2));
}

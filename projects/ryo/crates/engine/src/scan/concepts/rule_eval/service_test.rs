//! Unit tests for `RuleEvalService`, `locate_answer_rows`, `build_incomplete_reads`, B6
//! restriction, and typed error preservation.
use super::interface::{NodeExecutionServicePort, NodeWorkerServicePort as _, RuleEvalServicePort};
use super::service;
use super::service::RuleEvalService;
use super::types::{LentFile, NodeEvalContext};
use crate::CompletenessParts;
use crate::completeness::types::IncompleteScope;
use crate::scan::concepts::answers::types::{AbsentWord, AnswerPlace, AnswerWords};
use crate::scan::concepts::crossing_origins::types::CrossingRegistry;
use crate::scan::concepts::fact_access::types::NoFactSource;
use crate::scan::concepts::file_inputs::types::{FileFactCache, WordSlice};
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, ExtentBounds, LanguageWalkSnapshot, NamedEntry, WordTranslationCache,
};
use crate::scan::concepts::file_visit::types::{
    GroupWorkerState, PreparedGroup, ReleaseSchedule, UpfrontRelationIndex,
};
use crate::scan::concepts::outcomes::types::PartialRead;
use crate::scan::errors::{FileRefusal, PartialCause, ProviderFault};
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{FileBytes, FileLanguage};
use crate::screen::types::{ScreenScratch, Screens};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{LanguageNumber, SourcePath};
use ryo_operators::Run;
use ryo_operators::completeness::interface::CompletenessServicePort;
use ryo_operators::completeness::types::AbsenceSensitivity;
use ryo_operators::prefix::interface::PrefixServicePort as _;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_operators::{
    AntijoinArguments, FileBuffers, FunctionItems, LogicalNode, NodeTable, OperatorCall,
    OperatorName, PlanInput, PlanInputList, PlanNodeId, Prepare as _, PrepareService,
    PreparedProgram, RelationInput, RunService, StepScope, StopsService,
};
use ryo_plan::lower::types::StepNodes;
use ryo_programs::{BoundPrograms, InputSource};
use ryo_relations::CatalogService;
use ryo_relations::catalog::interface::Catalog as _;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::{LanguageName, RelationName};
use ryo_relations::row_writer::types::Missing;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextLookup};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{
    ByteSpan, CellKind, CellWord, ColumnName, Count, RowCount, ShapeColumn,
};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::locate::interface::LocateServicePort;
use ryo_tree::locate::types::{Line, LineColumn, Place, PlaceBytes};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::Presence;
use ryo_tree::trees::interface::TreesServicePort;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

type TestStore = Store;

/// Bind the selected node worker while the antijoin's buffers are borrowed.
fn execution<'a, Nodes>(
    nodes: &'a Nodes,
    ctx: &'a NodeEvalContext<'a, TestStore>,
    group: &'a mut GroupWorkerState<TestStore>,
    lent: &'a mut Option<LentFile<'_, NoFactSource>>,
    locate: &'a mut impl FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
) -> impl NodeExecutionServicePort<TestStore>
where
    Nodes: RuleEvalServicePort<TestStore, Off>,
{
    Nodes::Worker::new(nodes, ctx, group, lent, locate)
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
    let mut buffers = FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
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
    let mut tree = TreesServicePort::empty(&crate::scan::service_test::fake_store::trees(Off));
    {
        let sink = tree.writer(Count::from(4_usize));
        sink.enter_node(1_u16.into(), 0_u16.into(), 0_u32.into());
        sink.leave_node(4_u32.into());
        let _fin = sink.finished();
    }
    let mut locator = crate::scan::service_test::fake_store::trees(Off).locate();
    let places = service::locate_answer_rows(&mut buffers, &table, &shape, tree.as_ref(), |span| {
        locate_test_span(&mut locator, b"a\nbc", span)
    });
    assert_eq!(places.len(), 1_usize);
    assert_eq!(places[0].line, Line::from(2_u32));
    assert_eq!(places[0].column, LineColumn::from(1_u32));
}

#[test]
fn build_incomplete_reads_matches_exact_catalog_relation_and_syntax_tree() {
    let snapshot = CatalogSnapshot::capture(&CatalogService);
    let [rel_left, rel_right, ..] = *CatalogService.all() else {
        panic!("expected at least two catalog relations");
    };
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("file".to_owned()),
        kind: CellKind::File,
    }]);
    let mut logical = ryo_operators::prepare::service::logical_program();
    let in_l = PlanInput::Catalog {
        input: RelationInput::from(0_u32),
        relation: rel_left,
        slot: CatalogService.number_of(rel_left),
    };
    let in_r = PlanInput::Catalog {
        input: RelationInput::from(1_u32),
        relation: rel_right,
        slot: CatalogService.number_of(rel_right),
    };
    ryo_operators::prepare::service::input(&mut logical, in_l, shape.clone());
    ryo_operators::prepare::service::input(&mut logical, in_r, shape);
    let left_call = OperatorCall::Base(RelationInput::from(0_u32));
    let right_call = OperatorCall::Base(RelationInput::from(1_u32));
    let left_arr = [in_l];
    let right_arr = [in_r];
    let left = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &left_call,
            inputs: PlanInputList(&left_arr),
            scope: StepScope::PerFile,
        },
    );
    let right = ryo_operators::prepare::service::node(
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
    let anti = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &anti_call,
            inputs: PlanInputList(&anti_in),
            scope: StepScope::PerFile,
        },
    );
    let kernels = crate::scan::service_test::test_kernels();
    let prepare = PrepareService::new(kernels, ryo_symbols::factory::new(Off), Off);
    let mut dict = InternServicePort::layer(
        &ryo_symbols::factory::new(Off),
        &FrozenDictionary::default(),
    );
    let plan = prepare.prepare(&logical, &[], &mut dict).expect("prepare");

    let file = FileId::from(4_u32);
    let partials = [PartialRead::catalog(
        rel_right,
        PartialCause::from("partial right".to_owned()),
        Missing::Any,
    )];
    let kernels_svc = crate::scan::service_test::test_kernels();
    let trees = crate::scan::service_test::fake_store::trees(Off);
    let runner_svc = RunService::new(
        kernels_svc,
        StopsService::new(
            FunctionItems::all(),
            ryo_operators::factory::new(Off, trees.lookup().clone()).prefix(),
            Off,
        ),
        Off,
    );
    let eval_svc = RuleEvalService::new(
        CompletenessParts {
            runner: runner_svc,
            operators: crate::scan::service_test::test_catalog(),
            classifier: crate::completeness::factory::new(Off),
        },
        ryo_symbols::factory::new(Off),
        crate::scan::service_test::fake_store::table(Off),
        trees.lookup().clone(),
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
    let mut logical = ryo_operators::prepare::service::logical_program();
    ryo_operators::prepare::service::input(
        &mut logical,
        PlanInput::Relation(0_u32.into()),
        shape.clone(),
    );
    let right_shape = if let PlanInput::Catalog { relation, .. } = right_input {
        CatalogSnapshot::capture(&CatalogService)
            .shape(relation)
            .expect("catalog source shape")
            .clone()
    } else {
        shape
    };
    ryo_operators::prepare::service::input(&mut logical, right_input, right_shape);
    let left_call = OperatorCall::Base(RelationInput::from(0_u32));
    let right_call = OperatorCall::Base(RelationInput::from(1_u32));
    let left_in = [PlanInput::Relation(0_u32.into())];
    let right_in = [right_input];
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
    let kernels = crate::scan::service_test::test_kernels();
    let prepare = PrepareService::new(kernels, ryo_symbols::factory::new(Off), Off);
    let mut dict = InternServicePort::layer(
        &ryo_symbols::factory::new(Off),
        &FrozenDictionary::default(),
    );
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

fn with_antijoin(
    right_input: PlanInput<'_>,
    right_source: InputSource,
    language: FileLanguage,
    check: impl FnOnce(NodeEvalContext<'_, TestStore>, &mut GroupWorkerState<TestStore>, PlanNodeId),
) {
    let snapshot = CatalogSnapshot::capture(&CatalogService);
    let walk = LanguageWalkSnapshot::default();
    let (plan, anti_node) = prepare_antijoin_plan(right_input);
    let left_name = RelationName::from("left_rel".to_owned());
    let right_name = RelationName::from("right_rel".to_owned());
    let bound = ryo_programs::bound_programs(
        plan,
        StepNodes::from(BTreeMap::new()),
        vec![InputSource::Named(left_name.clone()), right_source],
        Vec::new(),
    );
    let group = antijoin_group(bound, &walk);
    let factory = Store::default();
    let reader_store = factory.worker(WorkerShare(Count::from(1_usize)));
    let mut worker_group = GroupWorkerState::<TestStore> {
        buffers: FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize)))),
        dictionary: InternServicePort::layer(
            &ryo_symbols::factory::new(Off),
            &FrozenDictionary::default(),
        ),
        fact_cache: FileFactCache::new(Count::from(CatalogService.all().len())),
        file_word_cache: WordTranslationCache::default(),
        named_word_cache: WordTranslationCache::default(),
        reserved: crate::scan::service_test::fake_store::table(Off)
            .reserved_words(CellWord::from(0_u64)),
        answer_words: AnswerWords::new(),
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
    let tree = TreesServicePort::empty(&crate::scan::service_test::fake_store::trees(Off));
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
struct RecordingPolicy<'a, P> {
    selected: P,
    withheld_inputs: &'a AtomicUsize,
}

impl<P> CompletenessServicePort for RecordingPolicy<'_, P>
where
    P: CompletenessServicePort,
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
        PlanInput::Catalog {
            input: RelationInput::from(1_u32),
            relation,
            slot: CatalogService.number_of(relation),
        },
        InputSource::Filled(relation),
        FileLanguage::Claimed(LanguageNumber::from(0_u32)),
        |ctx, worker, node| {
            let trees = crate::scan::service_test::fake_store::trees(Off);
            let runner = RunService::new(
                crate::scan::service_test::test_kernels(),
                StopsService::new(
                    FunctionItems::all(),
                    ryo_operators::factory::new(Off, trees.lookup().clone()).prefix(),
                    Off,
                ),
                Off,
            );
            let withheld_inputs = AtomicUsize::new(0);
            let selected = crate::completeness::factory::new(Off);
            let eval = super::factory::new(
                CompletenessParts {
                    runner,
                    operators: crate::scan::service_test::test_catalog(),
                    classifier: RecordingPolicy {
                        selected,
                        withheld_inputs: &withheld_inputs,
                    },
                },
                ryo_symbols::factory::new(Off),
                crate::scan::service_test::fake_store::table(Off),
                trees.lookup().clone(),
                Off,
            );
            let mut lent: Option<LentFile<'_, NoFactSource>> = None;
            let mut locator = crate::scan::service_test::fake_store::trees(Off).locate();
            let mut locate =
                |span, source: FileBytes<'_>| locate_test_span(&mut locator, source.into(), span);
            let mut partials = Vec::new();
            assert_eq!(worker.fact_cache.partials_len(), Count::from(0_usize));
            let rows = execution(&eval, &ctx, worker, &mut lent, &mut locate)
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
            assert!(matches!(
                ryo_operators::run::service::table(&worker.buffers, node),
                NodeTable::Absent
            ));
        },
    );
}

/// Deliberately treat even a negative operation as monotonic to isolate lookup from policy.
struct PermissivePolicy<'a> {
    bases: &'a AtomicUsize,
    negatives: &'a AtomicUsize,
}

impl CompletenessServicePort for PermissivePolicy<'_> {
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
        PlanInput::Relation(1_u32.into()),
        InputSource::Named(RelationName::from("right_rel".to_owned())),
        FileLanguage::Unclaimed,
        |ctx, worker, node| {
            let trees = crate::scan::service_test::fake_store::trees(Off);
            let runner = RunService::new(
                crate::scan::service_test::test_kernels(),
                StopsService::new(
                    FunctionItems::all(),
                    ryo_operators::factory::new(Off, trees.lookup().clone()).prefix(),
                    Off,
                ),
                Off,
            );
            let bases = AtomicUsize::new(0);
            let negatives = AtomicUsize::new(0);
            let eval = RuleEvalService::new(
                CompletenessParts {
                    runner,
                    operators: crate::scan::service_test::test_catalog(),
                    classifier: PermissivePolicy {
                        bases: &bases,
                        negatives: &negatives,
                    },
                },
                ryo_symbols::factory::new(Off),
                crate::scan::service_test::fake_store::table(Off),
                trees.lookup().clone(),
                Off,
            );
            let mut partials = vec![PartialRead::named(
                RelationName::from("right_rel".to_owned()),
                PartialCause::from("right partial".to_owned()),
                Missing::Any,
            )];
            let plan = ryo_programs::bound_plan(&ctx.group.bound);
            let reads = eval.build_incomplete_reads(
                plan,
                node,
                ctx.catalog,
                ctx.file,
                Presence::Absent,
                &partials,
            );
            let inputs = ryo_operators::prepare::service::inputs(plan, node);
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
            let mut lent: Option<LentFile<'_, NoFactSource>> = None;
            let mut locator = trees.locate();
            let mut locate =
                |span, source: FileBytes<'_>| locate_test_span(&mut locator, source.into(), span);
            let rows = execution(&eval, &ctx, worker, &mut lent, &mut locate)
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
        PlanInput::Relation(1_u32.into()),
        InputSource::Named(RelationName::from("right_rel".to_owned())),
        FileLanguage::Unclaimed,
        |eval_ctx, worker_group, anti_node| {
            let right_name = RelationName::from("right_rel".to_owned());
            let lang = eval_ctx.language_name;
            let kernels = crate::scan::service_test::test_kernels();
            let trees = crate::scan::service_test::fake_store::trees(Off);
            let runner = RunService::new(
                kernels,
                StopsService::new(
                    FunctionItems::all(),
                    ryo_operators::factory::new(Off, trees.lookup().clone()).prefix(),
                    Off,
                ),
                Off,
            );
            let eval_svc = super::factory::new(
                CompletenessParts {
                    runner,
                    operators: crate::scan::service_test::test_catalog(),
                    classifier: crate::completeness::factory::new(Off),
                },
                ryo_symbols::factory::new(Off),
                crate::scan::service_test::fake_store::table(Off),
                trees.lookup().clone(),
                Off,
            );
            let mut lent: Option<LentFile<'_, NoFactSource>> = None;

            // 1) Complete right input: Antijoin produces 1 row.
            let mut no_partials = Vec::new();
            let mut locator = crate::scan::service_test::fake_store::trees(Off).locate();
            let mut locate =
                |span, source: FileBytes<'_>| locate_test_span(&mut locator, source.into(), span);
            let complete_rows =
                execution(&eval_svc, &eval_ctx, worker_group, &mut lent, &mut locate)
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
                execution(&eval_svc, &eval_ctx, worker_group, &mut lent, &mut locate)
                    .evaluate_cut_step(anti_node, &mut with_partial)
                    .expect("restricted antijoin ok")
                    .map_or(0_usize, |cut| usize::from(cut.rows));
            assert_eq!(
                restricted_rows, 0_usize,
                "restrict_uncertain must withhold uncertain Antijoin rows over a partial right input"
            );

            // The restricted result must never overwrite the complete memoized answer.
            let restored = ryo_operators::run::service::table(&worker_group.buffers, anti_node);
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
            ryo_operators::run::service::ended(&mut worker_group.buffers);
            let err = execution(&eval_svc, &err_ctx, worker_group, &mut lent, &mut locate)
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
        CompletenessParts {
            runner: (),
            operators: crate::scan::service_test::test_catalog(),
            classifier: crate::completeness::factory::new(Off),
        },
        ryo_symbols::factory::new(kit.clone()),
        crate::scan::service_test::fake_store::table(kit.clone()),
        crate::scan::service_test::fake_store::trees(kit.clone())
            .lookup()
            .clone(),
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

#[test]
fn the_selected_node_worker_reads_the_active_plan_dictionary_and_tree() {
    let trees = crate::scan::service_test::fake_store::trees(Off);
    let runner = RunService::new(
        crate::scan::service_test::test_kernels(),
        StopsService::new(
            FunctionItems::all(),
            ryo_operators::factory::new(Off, trees.lookup().clone()).prefix(),
            Off,
        ),
        Off,
    );
    let (plan, _anti) = prepare_antijoin_plan(PlanInput::Relation(1_u32.into()));
    assert_eq!(
        Run::<TestStore>::prefix(&runner).has_matchers(&plan),
        Presence::Absent
    );
    let service = super::factory::new(
        CompletenessParts {
            runner,
            operators: crate::scan::service_test::test_catalog(),
            classifier: crate::completeness::factory::new(Off),
        },
        ryo_symbols::factory::new(Off),
        crate::scan::service_test::fake_store::table(Off),
        trees.lookup().clone(),
        Off,
    );
    check(&service);
}

fn check(service: &impl RuleEvalServicePort<TestStore, Off>) {
    let symbols = ryo_symbols::factory::new(Off);
    let mut words = symbols.layer(&FrozenDictionary::default());
    let key = TextBytes::from(&b"binding"[..]);
    let binding = symbols.intern(&mut words, key);
    assert_eq!(service.find_word(&words, key), TextLookup::Found(binding));
    assert_eq!(
        service.find_word(&words, TextBytes::from(&b"unknown"[..])),
        TextLookup::Missing
    );

    let mut file = crate::scan::service_test::fake_store::trees(Off).empty();
    let writer = file.writer(4.into());
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.decoded_token(2.into(), 1.into(), 1.into(), 2.into(), "x".into());
    writer.leave_node(3.into());
    let columns = writer.finished().as_ref();
    assert_eq!(
        service.child_rows(columns, 0.into()).collect::<Vec<_>>(),
        [1.into()]
    );
    assert_eq!(service.child_rows(columns, 1.into()).count(), 0);
}

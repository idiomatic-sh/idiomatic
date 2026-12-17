//! Unit tests for `restrict_uncertain`, `covered_empty`, and `reachable_partials`.
use super::service;
use super::service::{EmptinessProof, RestrictionReader};
use super::types::{IncompleteRead, IncompleteScope};
use crate::completeness::types::CompletenessParts;
use crate::scan::service_test::fake_store::{Store, TestTable};
use instrumentation::Off;
use ryo_operators::OperatorCatalogService;
use ryo_operators::OperatorItems;
use ryo_operators::PrepareService;
use ryo_operators::completeness::interface::CompletenessServicePort;
use ryo_operators::completeness::types::AbsenceSensitivity;
use ryo_operators::file_resources::interface::FileResourcesServicePort as Resources;
use ryo_operators::file_resources::types::CapturePath;
use ryo_operators::file_resources::types::OpenFileBytes;
use ryo_operators::operands::types::AsOfBound;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::schema::OperatorCall;
use ryo_operators::operator_catalog::types::AntijoinArguments;
use ryo_operators::operator_catalog::types::AsOfArguments;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::operator_catalog::types::ProjectArguments;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort as PlanInputs;
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::prepare::types::BoundObservationPlace;
use ryo_operators::prepare::types::Demand;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::LogicalNode;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::PlanInputList;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::render_rows::interface::RenderRowsServicePort as RenderRows;
use ryo_operators::render_rows::types::RenderOutcome;
use ryo_operators::render_rows::types::RenderRequest;
use ryo_operators::run::interface::RunServicePort as Run;
use ryo_operators::run::types::AdmittedSubjects;
use ryo_operators::run::types::FactRows;
use ryo_operators::run::types::FileBuffers;
use ryo_operators::run::types::HeldRows;
use ryo_operators::run::types::NativeExtent;
use ryo_operators::run::types::NodeTable;
use ryo_operators::run::types::RunPhase;
use ryo_operators::run::types::TextCarriage;
use ryo_operators::run::types::TraversalFieldWords as FieldWords;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId, TextLookup};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, Count, RowCount, RowNumber, ShapeColumn,
};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::FileColumns;
use ryo_tree::trees::interface::TreesServicePort;
use std::sync::Mutex;

type TestStore = Store;

struct DummyInputs<T> {
    tree: T,
    after_last_file: bool,
}

impl<T: TreeReadServicePort> PlanInputs<TestStore> for DummyInputs<T> {
    type TreeReader = T::Lookup;
    fn facts(&self, _relation: RelationInput) -> FactRows<TestTable> {
        FactRows::Refused(OperatorFault::MissingInput)
    }
    fn fill(
        &mut self,
        _relation: RelationInput,
        _demand: &Demand,
        _buffers: &mut FileBuffers<TestStore>,
        _symbols: &mut Dictionary,
    ) -> Result<(), OperatorFault> {
        Err(OperatorFault::MissingInput)
    }
    fn frontier(&self, _place: FrontierPlace) -> HeldRows<TestTable> {
        HeldRows::Withheld(0_u32.into())
    }
    fn hosted(&self, _number: HostedNumber) -> HeldRows<TestTable> {
        HeldRows::Withheld(0_u32.into())
    }
    fn supplied(&self, _number: InputNumber) -> HeldRows<TestTable> {
        HeldRows::Withheld(0_u32.into())
    }
    fn observation(&self, _place: BoundObservationPlace) -> HeldRows<TestTable> {
        HeldRows::Withheld(0_u32.into())
    }
    fn tree_reader(&self) -> &Self::TreeReader {
        self.tree.lookup()
    }
    fn tree(&self) -> &FileColumns {
        self.tree.as_ref()
    }
    fn phase(&self) -> RunPhase<'_> {
        if self.after_last_file {
            RunPhase::AfterLastFile(AdmittedSubjects(&[]))
        } else {
            RunPhase::File(CellWord::from(0_u64))
        }
    }
    fn kind_words(&self) -> &[CellWord] {
        &[]
    }
    fn field_words(&self) -> FieldWords<'_> {
        FieldWords::Fixed(&[])
    }
    fn native_extent(&self, _relation: RelationInput) -> NativeExtent {
        NativeExtent::Filled
    }
    fn text_kinds(&self) -> &[TextCarriage] {
        &[]
    }
}

struct DummyRender;
impl RenderRows for DummyRender {
    fn render<'a>(
        &mut self,
        _requests: impl Iterator<Item = RenderRequest<'a>>,
        _each: impl FnMut(RenderOutcome) -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault> {
        Ok(())
    }
}

struct DummyResources<D> {
    dictionaries: D,
    dict: Dictionary,
    absent: TextId,
}

impl<D: InternServicePort<Instruments = Off>> Resources for DummyResources<D> {
    type Render<'a> = DummyRender;
    fn path(&self, _file: CellWord) -> TextBytes<'_> {
        TextBytes::from(&b""[..])
    }
    fn capture_path(&self, _file: CellWord) -> Result<CapturePath, OperatorFault> {
        Err(OperatorFault::UnboundCaptureFile)
    }
    fn absent_word(&self) -> TextId {
        self.absent
    }
    fn renderer(&mut self) -> Self::Render<'_> {
        DummyRender
    }
    fn source(&self) -> OpenFileBytes<'_> {
        OpenFileBytes::from(&b""[..])
    }
    fn words(&self) -> &Dictionary {
        &self.dict
    }
    fn find_word(&self, text: TextBytes<'_>) -> TextLookup {
        self.dictionaries.find(&self.dict, text)
    }
    fn intern_word(&mut self, text: TextBytes<'_>) -> TextId {
        self.dictionaries.intern(&mut self.dict, text)
    }
    fn symbols(&mut self) -> &mut Dictionary {
        &mut self.dict
    }
}

struct RecordingRunner<Prefix> {
    prefix: Prefix,
    excluded_seen: Mutex<Vec<u64>>,
    run_rows: Result<Vec<(u64, u64)>, OperatorFault>,
}

impl<Prefix: PrefixServicePort> Run<TestStore> for RecordingRunner<Prefix> {
    type Prefix = Prefix;
    fn prefix(&self) -> &Self::Prefix {
        &self.prefix
    }
    fn run(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<TestStore>,
        _inputs: &mut impl PlanInputs<TestStore>,
        _resources: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        let rows = self.run_rows.as_ref().map_err(Clone::clone)?;
        let shape = ryo_operators::prepare::types::PreparedNode::from((program, node)).shape;
        let prepared = buffers.writes().prepare(shape);
        let mut writer = buffers
            .writes()
            .write(&prepared, RowCount::from(rows.len()));
        for &(file, val) in rows {
            writer.row(&[CellWord::from(file), CellWord::from(val)]);
        }
        ryo_operators::run::service::seed(buffers, node, writer.finish());
        Ok(())
    }

    fn as_of_excluding(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded_files: &[CellWord],
        buffers: &mut FileBuffers<TestStore>,
        _inputs: &mut impl PlanInputs<TestStore>,
        _resources: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        self.excluded_seen
            .lock()
            .expect("lock")
            .extend(excluded_files.iter().copied().map(u64::from));
        let shape = ryo_operators::prepare::types::PreparedNode::from((program, node)).shape;
        let prepared = buffers.writes().prepare(shape);
        let writer = buffers.writes().write(&prepared, RowCount::from(0_usize));
        ryo_operators::run::service::seed(buffers, node, writer.finish());
        Ok(())
    }
}

fn file_val_shape() -> Shape {
    Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: ColumnName::from("val".to_owned()),
            kind: CellKind::Number,
        },
    ])
}

fn two_input_program(
    call: &OperatorCall,
    scope: StepScope,
) -> (PreparedProgram, PlanNodeId, PlanNodeId, PlanNodeId) {
    let mut logical = ryo_operators::prepare::service::logical_program();
    let src0 = PlanInput::Supplied(InputNumber::from(0_usize));
    let src1 = PlanInput::Supplied(InputNumber::from(1_usize));
    ryo_operators::prepare::service::input(&mut logical, src0, file_val_shape());
    ryo_operators::prepare::service::input(&mut logical, src1, file_val_shape());
    let cols = vec![
        ColumnName::from("file".to_owned()),
        ColumnName::from("val".to_owned()),
    ];
    let left_call = OperatorCall::Project(ProjectArguments {
        from: 0_usize.into(),
        columns: cols.clone(),
    });
    let right_call = OperatorCall::Project(ProjectArguments {
        from: 0_usize.into(),
        columns: cols,
    });
    let left_in = [src0];
    let right_in = [src1];
    let left = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &left_call,
            inputs: PlanInputList(&left_in),
            scope,
        },
    );
    let right = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &right_call,
            inputs: PlanInputList(&right_in),
            scope,
        },
    );
    let top_in = [PlanInput::Node(left), PlanInput::Node(right)];
    let top = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call,
            inputs: PlanInputList(&top_in),
            scope,
        },
    );
    let kernels = crate::scan::service_test::test_kernels();
    let prepare = PrepareService::new(kernels, ryo_symbols::factory::new(Off), Off);
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let plan = prepare.prepare(&logical, &[], &mut dict).expect("prepare");
    (plan, left, right, top)
}

fn antijoin_program() -> (PreparedProgram, PlanNodeId, PlanNodeId, PlanNodeId) {
    let anti_call = OperatorCall::Antijoin(AntijoinArguments {
        left: 0_usize.into(),
        right: 1_usize.into(),
        left_on: vec![ColumnName::from("file".to_owned())],
        right_on: vec![ColumnName::from("file".to_owned())],
    });
    two_input_program(&anti_call, StepScope::PerFile)
}

#[test]
fn restrict_uncertain_withholds_in_file_phase_and_filters_in_cross_file_phase() {
    let (plan, left, right, anti) = antijoin_program();
    let factory = Store::default();
    let mut buffers = FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let trees = crate::scan::service_test::fake_store::trees(Off);
    let runner = RecordingRunner {
        prefix: ryo_operators::factory::new(Off, trees.lookup().clone()).prefix(),
        excluded_seen: Mutex::new(Vec::new()),
        run_rows: Ok(vec![(1_u64, 10_u64), (2_u64, 20_u64)]),
    };
    let mut resources = DummyResources {
        dictionaries: ryo_symbols::factory::new(Off),
        dict: ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default()),
        absent: TextId::from(0_u32),
    };
    let incomplete = [IncompleteRead {
        input: right,
        scope: IncompleteScope::File(FileId::from(1_u32)),
    }];

    // In per-file phase, antijoin is withheld completely (0 rows).
    let mut file_inputs = DummyInputs {
        tree: TreesServicePort::empty(&trees),
        after_last_file: false,
    };
    let completeness = CompletenessParts {
        runner,
        operators: OperatorCatalogService::new(OperatorItems::all(), Off),
        classifier: super::factory::new(Off),
    };
    RestrictionReader {
        runner: &completeness.runner,
        operators: &completeness.operators,
        classifier: &completeness.classifier,
        buffers: &mut buffers,
        inputs: &mut file_inputs,
        resources: &mut resources,
    }
    .restrict_uncertain(&plan, anti, &incomplete)
    .expect("file-phase restrict");
    if let NodeTable::Materialized(table) = ryo_operators::run::service::table(&buffers, anti) {
        let reader = buffers.as_ref().read(&table);
        assert_eq!(reader.rows(), RowCount::from(0_usize));
    } else {
        panic!("expected materialized empty table");
    }

    // In cross-file phase, only file 1 is withheld and file 2 survives.
    let mut cross_inputs = DummyInputs {
        tree: TreesServicePort::empty(&trees),
        after_last_file: true,
    };
    RestrictionReader {
        runner: &completeness.runner,
        operators: &completeness.operators,
        classifier: &completeness.classifier,
        buffers: &mut buffers,
        inputs: &mut cross_inputs,
        resources: &mut resources,
    }
    .restrict_uncertain(&plan, anti, &incomplete)
    .expect("cross-file restrict");
    if let NodeTable::Materialized(table) = ryo_operators::run::service::table(&buffers, anti) {
        let reader = buffers.as_ref().read(&table);
        assert_eq!(reader.rows(), RowCount::from(1_usize));
        assert_eq!(
            u64::from(reader.cell(RowNumber::from(0_u32), ColumnNumber::from(0_u32))),
            2_u64
        );
    } else {
        panic!("expected filtered table");
    }

    // Covered empty and reachable partials: if `left` is proved empty, `anti` is covered empty.
    let to_proof = |matched: bool| {
        if matched {
            EmptinessProof::ProvedEmpty
        } else {
            EmptinessProof::NotProved
        }
    };
    assert_eq!(
        service::covered_empty(&plan, anti, |node| to_proof(node == left)),
        EmptinessProof::ProvedEmpty
    );
    assert_eq!(
        service::covered_empty(&plan, anti, |node| to_proof(node == right)),
        EmptinessProof::NotProved
    );
    let reached = service::reachable_partials(&plan, anti, |node| to_proof(node == left));
    assert!(reached.is_empty());
    let _count = ryo_symbols::factory::new(Off).count(&resources.dict);
}

#[test]
fn restrict_uncertain_excludes_files_on_as_of() {
    let as_of_call = OperatorCall::AsOf(AsOfArguments {
        left: 0_usize.into(),
        right: 1_usize.into(),
        left_on: vec![ColumnName::from("file".to_owned())],
        right_on: vec![ColumnName::from("file".to_owned())],
        left_order: ColumnName::from("val".to_owned()),
        right_order: ColumnName::from("val".to_owned()),
        bound: AsOfBound::Before,
        output: Vec::new(),
    });
    let (plan, _left, right, as_of_node) = two_input_program(&as_of_call, StepScope::CrossFile);
    let dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let factory = Store::default();
    let mut buffers = FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let trees = crate::scan::service_test::fake_store::trees(Off);
    let runner = RecordingRunner {
        prefix: ryo_operators::factory::new(Off, trees.lookup().clone()).prefix(),
        excluded_seen: Mutex::new(Vec::new()),
        run_rows: Ok(Vec::new()),
    };
    let mut inputs = DummyInputs {
        tree: TreesServicePort::empty(&trees),
        after_last_file: true,
    };
    let mut resources = DummyResources {
        dictionaries: ryo_symbols::factory::new(Off),
        dict,
        absent: TextId::from(0_u32),
    };
    let incomplete = [IncompleteRead {
        input: right,
        scope: IncompleteScope::File(FileId::from(5_u32)),
    }];
    let completeness = CompletenessParts {
        runner,
        operators: OperatorCatalogService::new(OperatorItems::all(), Off),
        classifier: super::factory::new(Off),
    };
    RestrictionReader {
        runner: &completeness.runner,
        operators: &completeness.operators,
        classifier: &completeness.classifier,
        buffers: &mut buffers,
        inputs: &mut inputs,
        resources: &mut resources,
    }
    .restrict_uncertain(&plan, as_of_node, &incomplete)
    .expect("as_of_excluding");
    assert_eq!(
        *completeness.runner.excluded_seen.lock().expect("lock"),
        vec![5_u64]
    );
}

#[test]
fn withholding_avoids_the_runner_but_scoped_filtering_propagates_its_fault() {
    let trees = crate::scan::service_test::fake_store::trees(Off);
    let runner = RecordingRunner {
        prefix: ryo_operators::factory::new(Off, trees.lookup().clone()).prefix(),
        excluded_seen: Mutex::new(Vec::new()),
        run_rows: Err(OperatorFault::SourceNotText),
    };
    let completeness = CompletenessParts {
        runner,
        operators: crate::scan::service_test::test_catalog(),
        classifier: super::factory::new(Off),
    };
    let (plan, _left, right, anti) = antijoin_program();
    let factory = Store::default();
    let mut buffers = FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let mut inputs = DummyInputs {
        tree: TreesServicePort::empty(&trees),
        after_last_file: false,
    };
    let dictionaries = ryo_symbols::factory::new(Off);
    let mut resources = DummyResources {
        dict: dictionaries.layer(&FrozenDictionary::default()),
        dictionaries,
        absent: TextId::from(0_u32),
    };
    let incomplete = [IncompleteRead {
        input: right,
        scope: IncompleteScope::File(FileId::from(1_u32)),
    }];
    assert_eq!(
        RestrictionReader {
            runner: &completeness.runner,
            operators: &completeness.operators,
            classifier: &completeness.classifier,
            buffers: &mut buffers,
            inputs: &mut inputs,
            resources: &mut resources
        }
        .restrict_uncertain(&plan, anti, &incomplete),
        Ok(())
    );
    let NodeTable::Materialized(table) = ryo_operators::run::service::table(&buffers, anti) else {
        panic!("an incomplete per-file antijoin must be materialized as empty");
    };
    assert_eq!(
        buffers.as_ref().read(&table).rows(),
        RowCount::from(0_usize)
    );
    let mut cross_inputs = DummyInputs {
        tree: TreesServicePort::empty(&trees),
        after_last_file: true,
    };
    assert_eq!(
        RestrictionReader {
            runner: &completeness.runner,
            operators: &completeness.operators,
            classifier: &completeness.classifier,
            buffers: &mut buffers,
            inputs: &mut cross_inputs,
            resources: &mut resources
        }
        .restrict_uncertain(&plan, anti, &incomplete),
        Err(OperatorFault::SourceNotText)
    );
}

#[test]
fn classifies_positive_negative_grouped_and_ordered_inputs() {
    check(&super::factory::new(Off));
}

fn check(policy: &impl CompletenessServicePort) {
    assert_eq!(
        policy.sensitivity_of(OperatorName::Project),
        AbsenceSensitivity::Monotonic
    );
    assert_eq!(
        policy.sensitivity_of(OperatorName::Antijoin),
        AbsenceSensitivity::WithholdInput(Count::from(1_usize))
    );
    assert_eq!(
        policy.sensitivity_of(OperatorName::GroupCount),
        AbsenceSensitivity::WithholdInput(Count::from(0_usize))
    );
    assert_eq!(
        policy.sensitivity_of(OperatorName::AsOf),
        AbsenceSensitivity::OrderedRight(Count::from(1_usize))
    );
}

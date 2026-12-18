//! Unit tests for `restrict_uncertain`, `covered_empty`, and `reachable_partials`.
use super::interface::{CompletenessServicePort, RestrictionServicePort as _};
use super::service;
use super::service::{CompletenessService, EmptinessProof, RestrictionState};
use super::types::NamedPartial;
use super::types::{IncompleteRead, IncompleteScope};
use crate::completeness::types::CompletenessParts;
use crate::scan::service_test;
use crate::scan::service_test::fake_store::{Store, TestTable};
use crate::scan::types::PartialRead;
use instrumentation::Off;
use ryo_operators::completeness::interface::CompletenessServicePort as Classifier;
use ryo_operators::completeness::types::AbsenceSensitivity;
use ryo_operators::file_resources::interface::FileResourcesServicePort as Resources;
use ryo_operators::file_resources::types::CapturePath;
use ryo_operators::file_resources::types::OpenFileBytes;
use ryo_operators::operands::types::AsOfBound;
use ryo_operators::operands::types::{OutputColumn, Side};
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_operators::operator_catalog::types::AntijoinArguments;
use ryo_operators::operator_catalog::types::AsOfArguments;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::operator_catalog::types::ProjectArguments;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort as PlanInputs;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::prepare::types::BoundObservationPlace;
use ryo_operators::prepare::types::Demand;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::LogicalNode;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::PlanInputList;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::relation_fill::interface::RelationFillServicePort;
use ryo_operators::render_rows::interface::RenderRowsServicePort as RenderRows;
use ryo_operators::render_rows::types::RenderOutcome;
use ryo_operators::render_rows::types::RenderRequest;
use ryo_operators::run::interface::RunServicePort as Run;
use ryo_operators::run::types::AdmittedSubjects;
use ryo_operators::run::types::FactRows;
use ryo_operators::run::types::HeldRows;
use ryo_operators::run::types::NativeExtent;
use ryo_operators::run::types::NodeTable;
use ryo_operators::run::types::RunPhase;
use ryo_operators::run::types::TextCarriage;
use ryo_operators::run::types::TraversalFieldWords as FieldWords;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::bind::types::BoundPrograms;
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
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::FileColumns;
use ryo_tree::trees::interface::TreesServicePort;

type TestStore = Store;

struct DummyInputs<T> {
    tree: T,
    after_last_file: bool,
    supplied: Option<[TestTable; 2]>,
}

struct MissingFill;
impl<'a, T, W> From<(&'a mut DummyInputs<T>, W, &'a mut Dictionary)> for MissingFill {
    fn from(_: (&'a mut DummyInputs<T>, W, &'a mut Dictionary)) -> Self {
        Self
    }
}
impl RelationFillServicePort for MissingFill {
    fn fill(self, _relation: RelationInput, _demand: &Demand) -> Result<(), OperatorFault> {
        Err(OperatorFault::MissingInput)
    }
}

impl<T: TreeReadServicePort> PlanInputs<TestStore> for DummyInputs<T> {
    type TreeReader = T::Lookup;
    fn facts(&self, _relation: RelationInput) -> FactRows<TestTable> {
        FactRows::Refused(OperatorFault::MissingInput)
    }
    type Fill<'a, W>
        = MissingFill
    where
        Self: 'a,
        W: WorkerWriteServicePort<Store = TestStore> + 'a;
    fn frontier(&self, _place: FrontierPlace) -> HeldRows<TestTable> {
        HeldRows::Withheld(0_u32.into())
    }
    fn hosted(&self, _number: HostedNumber) -> HeldRows<TestTable> {
        HeldRows::Withheld(0_u32.into())
    }
    fn supplied(&self, number: InputNumber) -> HeldRows<TestTable> {
        let Some(rows) = &self.supplied else {
            return HeldRows::Withheld(7_u32.into());
        };
        let index = usize::from(number != InputNumber::from(0_usize));
        HeldRows::Held(rows[index].clone())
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
        requests: impl Iterator<Item = RenderRequest<'a>>,
    ) -> impl Iterator<Item = Result<RenderOutcome, OperatorFault>> {
        requests.map(|_| Ok(RenderOutcome::NotApplicable))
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

fn restrict<R, P, Op, T, D>(
    completeness: &mut CompletenessParts<R, P, Op>,
    inputs: &mut DummyInputs<T>,
    resources: &mut DummyResources<D>,
    plan: &PreparedProgram,
    node: PlanNodeId,
    incomplete: &[IncompleteRead],
) -> Result<(), OperatorFault>
where
    R: Run<Store>,
    P: CompletenessServicePort,
    Op: OperatorCatalogServicePort,
    T: TreeReadServicePort,
    D: InternServicePort<Instruments = Off>,
{
    P::Restriction::<'_, Store, _, _, _, _>::from((
        &completeness.classifier,
        &mut completeness.runner,
        &completeness.operators,
        inputs,
        resources,
    ))
    .restrict_uncertain(plan, node, incomplete)
}

fn rows(worker: &mut impl Run<Store>, values: &[(u64, u64)]) -> TestTable {
    let shape = worker.writes().prepare(&file_val_shape());
    let mut writer = worker.writes().write(&shape, RowCount::from(values.len()));
    for &(file, val) in values {
        writer.row(&[CellWord::from(file), CellWord::from(val)]);
    }
    writer.finish()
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
    let graph = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    let src0 = PlanInput::Supplied(InputNumber::from(0_usize));
    let src1 = PlanInput::Supplied(InputNumber::from(1_usize));
    graph.input(&mut logical, src0, file_val_shape());
    graph.input(&mut logical, src1, file_val_shape());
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
    let left = graph.node(
        &mut logical,
        LogicalNode {
            call: &left_call,
            inputs: PlanInputList(&left_in),
            scope,
        },
    );
    let right = graph.node(
        &mut logical,
        LogicalNode {
            call: &right_call,
            inputs: PlanInputList(&right_in),
            scope,
        },
    );
    let top_in = [PlanInput::Node(left), PlanInput::Node(right)];
    let top = graph.node(
        &mut logical,
        LogicalNode {
            call,
            inputs: PlanInputList(&top_in),
            scope,
        },
    );
    let prepare = service_test::test_prepare();
    let mut dict = service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    let plan = prepare.prepare(&logical, &[], &mut dict).expect("prepare");
    (plan, left, right, top)
}

fn antijoin_program(scope: StepScope) -> (PreparedProgram, PlanNodeId, PlanNodeId, PlanNodeId) {
    let anti_call = OperatorCall::Antijoin(AntijoinArguments {
        left: 0_usize.into(),
        right: 1_usize.into(),
        left_on: vec![ColumnName::from("file".to_owned())],
        right_on: vec![ColumnName::from("file".to_owned())],
    });
    two_input_program(&anti_call, scope)
}

#[test]
fn restrict_uncertain_withholds_in_file_phase_and_filters_in_cross_file_phase() {
    let (plan, _left, right, anti) = antijoin_program(StepScope::PerFile);
    let trees = service_test::fake_store::trees(Off);
    let runner = service_test::runner(
        Store::default().worker(WorkerShare(Count::from(1_usize))),
        Off,
    );
    let mut resources = DummyResources {
        dictionaries: service_test::dictionaries(Off),
        dict: service_test::dictionaries(Off).layer(&FrozenDictionary::default()),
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
        supplied: None,
    };
    let mut completeness = CompletenessParts {
        runner,
        operators: service_test::test_catalog(),
        classifier: super::factory::new(Off),
    };
    restrict(
        &mut completeness,
        &mut file_inputs,
        &mut resources,
        &plan,
        anti,
        &incomplete,
    )
    .expect("file-phase restrict");
    if let NodeTable::Materialized(table) = completeness.runner.table(anti) {
        let reader = completeness.runner.as_ref().read(&table);
        assert_eq!(reader.rows(), RowCount::from(0_usize));
    } else {
        panic!("expected materialized empty table");
    }

    // In cross-file phase, only file 1 is withheld and file 2 survives.
    // Seeded restrictions are request-scoped. Release those seeds before changing programs.
    completeness.runner.clear_file_memo();
    completeness.runner.request_ended();
    assert!(matches!(completeness.runner.table(anti), NodeTable::Absent));
    let (cross_plan, left, cross_right, cross_anti) = antijoin_program(StepScope::CrossFile);
    let cross_incomplete = [IncompleteRead {
        input: cross_right,
        scope: IncompleteScope::File(FileId::from(1_u32)),
    }];
    let mut cross_inputs = DummyInputs {
        tree: TreesServicePort::empty(&trees),
        after_last_file: true,
        supplied: Some([
            rows(&mut completeness.runner, &[(1, 10), (2, 20)]),
            rows(&mut completeness.runner, &[]),
        ]),
    };
    restrict(
        &mut completeness,
        &mut cross_inputs,
        &mut resources,
        &cross_plan,
        cross_anti,
        &cross_incomplete,
    )
    .expect("cross-file restrict");
    if let NodeTable::Materialized(table) = completeness.runner.table(cross_anti) {
        let reader = completeness.runner.as_ref().read(&table);
        assert_eq!(reader.rows(), RowCount::from(1_usize));
        assert_eq!(
            u64::from(reader.cell(RowNumber::from(0_u32), ColumnNumber::from(0_u32))),
            2_u64
        );
    } else {
        panic!("expected filtered table");
    }

    // Covered empty and reachable partials: if `left` is proved empty, `cross_anti` is covered empty.
    let to_proof = |matched: bool| {
        if matched {
            EmptinessProof::ProvedEmpty
        } else {
            EmptinessProof::NotProved
        }
    };
    assert_eq!(
        service::covered_empty(&cross_plan, cross_anti, |node| to_proof(node == left)),
        EmptinessProof::ProvedEmpty
    );
    assert_eq!(
        service::covered_empty(&cross_plan, cross_anti, |node| to_proof(node == right)),
        EmptinessProof::NotProved
    );
    let reached =
        service::reachable_partials(&cross_plan, cross_anti, |node| to_proof(node == left));
    assert!(reached.is_empty());
    let _count = service_test::dictionaries(Off).count(&resources.dict);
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
        output: vec![OutputColumn {
            name: ColumnName::from("file".to_owned()),
            side: Side::Left,
            column: ColumnName::from("file".to_owned()),
        }],
    });
    let (plan, _left, right, as_of_node) = two_input_program(&as_of_call, StepScope::CrossFile);
    let dict = service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    let trees = service_test::fake_store::trees(Off);
    let mut runner = service_test::runner(
        Store::default().worker(WorkerShare(Count::from(1_usize))),
        Off,
    );
    let mut inputs = DummyInputs {
        tree: TreesServicePort::empty(&trees),
        after_last_file: true,
        supplied: Some([
            rows(&mut runner, &[(5, 10), (6, 20)]),
            rows(&mut runner, &[(5, 1), (6, 2)]),
        ]),
    };
    let mut resources = DummyResources {
        dictionaries: service_test::dictionaries(Off),
        dict,
        absent: TextId::from(0_u32),
    };
    let incomplete = [IncompleteRead {
        input: right,
        scope: IncompleteScope::File(FileId::from(5_u32)),
    }];
    let mut completeness = CompletenessParts {
        runner,
        operators: service_test::test_catalog(),
        classifier: super::factory::new(Off),
    };
    restrict(
        &mut completeness,
        &mut inputs,
        &mut resources,
        &plan,
        as_of_node,
        &incomplete,
    )
    .expect("as_of_excluding");
    let NodeTable::Materialized(table) = completeness.runner.table(as_of_node) else {
        panic!("the unaffected file must keep its as-of match");
    };
    let reader = completeness.runner.as_ref().read(&table);
    assert_eq!(reader.rows(), RowCount::from(1_usize));
    assert_eq!(
        u64::from(reader.cell(RowNumber::from(0_u32), ColumnNumber::from(0_u32))),
        6_u64
    );
}

#[test]
fn withholding_avoids_the_runner_but_scoped_filtering_propagates_its_fault() {
    let trees = service_test::fake_store::trees(Off);
    let runner = service_test::runner(
        Store::default().worker(WorkerShare(Count::from(1_usize))),
        Off,
    );
    let mut completeness = CompletenessParts {
        runner,
        operators: service_test::test_catalog(),
        classifier: super::factory::new(Off),
    };
    let (plan, _left, right, anti) = antijoin_program(StepScope::PerFile);
    let mut inputs = DummyInputs {
        tree: TreesServicePort::empty(&trees),
        after_last_file: false,
        supplied: None,
    };
    let dictionaries = service_test::dictionaries(Off);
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
        restrict(
            &mut completeness,
            &mut inputs,
            &mut resources,
            &plan,
            anti,
            &incomplete
        ),
        Ok(())
    );
    let NodeTable::Materialized(table) = completeness.runner.table(anti) else {
        panic!("an incomplete per-file antijoin must be materialized as empty");
    };
    assert_eq!(
        completeness.runner.as_ref().read(&table).rows(),
        RowCount::from(0_usize)
    );
    // Seeded restrictions are request-scoped. Release those seeds before changing programs.
    completeness.runner.clear_file_memo();
    completeness.runner.request_ended();
    assert!(matches!(completeness.runner.table(anti), NodeTable::Absent));
    let (cross_plan, _cross_left, cross_right, cross_anti) = antijoin_program(StepScope::CrossFile);
    let cross_incomplete = [IncompleteRead {
        input: cross_right,
        scope: IncompleteScope::File(FileId::from(1_u32)),
    }];
    let mut cross_inputs = DummyInputs {
        tree: TreesServicePort::empty(&trees),
        after_last_file: true,
        supplied: None,
    };
    assert_eq!(
        restrict(
            &mut completeness,
            &mut cross_inputs,
            &mut resources,
            &cross_plan,
            cross_anti,
            &cross_incomplete
        ),
        Err(OperatorFault::Withheld(7_u32.into()))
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

/// Substitute only the sensitivity decision. The real restriction traversal
/// and the same worker loans must produce all observed policy calls.
pub(crate) fn classified(policy: impl Classifier) -> impl CompletenessServicePort {
    Selected(policy)
}
struct Selected<P>(P);
impl<P: Classifier> Classifier for Selected<P> {
    fn sensitivity_of(&self, name: OperatorName) -> AbsenceSensitivity {
        self.0.sensitivity_of(name)
    }
}
impl<P: Classifier> CompletenessServicePort for Selected<P> {
    type Restriction<'a, S, R, Op, Input, Context>
        = CompletenessService<&'a Self, RestrictionState<'a, S, R, Op, Input, Context>>
    where
        Self: 'a,
        S: Tables,
        R: Run<S> + 'a,
        Op: OperatorCatalogServicePort + 'a,
        Input: PlanInputs<S> + 'a,
        Context: Resources + 'a;
    fn collect_rule_partials<'a>(
        &self,
        bound: &BoundPrograms,
        binding_num: BindingNumber,
        layout_partials: &[PartialRead],
        named: impl Iterator<Item = NamedPartial<'a>>,
    ) -> Vec<PartialRead> {
        super::factory::new(Off).collect_rule_partials(bound, binding_num, layout_partials, named)
    }
}

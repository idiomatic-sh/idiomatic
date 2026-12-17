//! The host's actual token, number of reads, ordered rows and dictionary spellings.
#![cfg(test)]
use crate::file_run::{factory as file_run, interface::FileRunServicePort as _};
use crate::operands::types::ConstantRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::RowsArguments;
use crate::operator_catalog::types::SharedRows;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::BoundObservationPlace;
use crate::prepare::types::Demand;
use crate::prepare::types::FrontierPlace;
use crate::prepare::types::HostedNumber;
use crate::prepare::types::InputNumber;
use crate::prepare::types::PlanInput;
use crate::prepare::types::PreparedNode;
use crate::relation_fill::interface::RelationFillServicePort;
use crate::run::types::FactRows;
use crate::run::types::HeldRows;
use crate::run::types::NativeExtent;
use crate::run::types::NodeTable;
use crate::run::types::RunPhase;
use crate::run::types::TextCarriage;
use crate::run::types::TraversalFieldWords;
use crate::steps::types::RelationInput;
use crate::test_observed::{Observed, Supply};
use crate::test_streams;
use crate::test_streams::number;
use crate::test_tables::{Store, TestTable};
use crate::test_worker;
use crate::test_worker::FixtureFill;
use crate::test_worker::Inputs;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::worker_write::interface::WorkerWriteServicePort;
use instrumentation::Off;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::FileColumns;
use std::cell::{Cell, RefCell};

const HELD: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/held_rows/test.rs";
const VALUE: &str =
    "crates/ryo/crates/operators/src/domain/physical_plan/types/held_rows/value_test.rs";

pub(super) struct Host<'a, Tree, const COUNTED: bool = false> {
    pub original: &'a mut Inputs<Tree, COUNTED>,
    pub calls: Cell<usize>,
    pub frontier: HeldRows<TestTable>,
}
impl<Tree: TreeReadServicePort, const COUNTED: bool> RelationFillServicePort
    for FixtureFill<'_, Host<'_, Tree, COUNTED>>
{
    fn fill(self, relation: RelationInput, demand: &Demand) -> Result<(), OperatorFault> {
        FixtureFill(self.0.original).fill(relation, demand)
    }
}
impl<Tree: TreeReadServicePort, const COUNTED: bool> PlanInputsServicePort<Store<COUNTED>>
    for Host<'_, Tree, COUNTED>
{
    type Fill<'fill, W>
        = FixtureFill<'fill, Self>
    where
        Self: 'fill,
        W: WorkerWriteServicePort<Store = Store<COUNTED>> + 'fill;

    type TreeReader = Tree::Lookup;
    fn hosted(&self, number: HostedNumber) -> HeldRows<TestTable> {
        self.calls.set(self.calls.get() + 1);
        self.original.hosted(number)
    }
    fn frontier(&self, place: FrontierPlace) -> HeldRows<TestTable> {
        assert_eq!(usize::from(place.input), 0);
        assert_eq!(u32::from(place.rule), 0);
        match &self.frontier {
            HeldRows::Held(table) => HeldRows::Held(table.clone()),
            HeldRows::Withheld(token) => HeldRows::Withheld(*token),
        }
    }
    fn facts(&self, relation: RelationInput) -> FactRows<TestTable> {
        self.original.facts(relation)
    }
    fn supplied(&self, number: InputNumber) -> HeldRows<TestTable> {
        self.original.supplied(number)
    }
    fn observation(&self, place: BoundObservationPlace) -> HeldRows<TestTable> {
        assert_eq!(u32::from(place.rule), 0);
        self.original.hosted(u32::from(place.input).into())
    }
    fn tree_reader(&self) -> &Self::TreeReader {
        self.original.tree_reader()
    }
    fn tree(&self) -> &FileColumns {
        self.original.tree()
    }
    fn phase(&self) -> RunPhase<'_> {
        self.original.phase()
    }
    fn kind_words(&self) -> &[CellWord] {
        self.original.kind_words()
    }
    fn field_words(&self) -> TraversalFieldWords<'_> {
        self.original.field_words()
    }
    fn native_extent(&self, relation: RelationInput) -> NativeExtent {
        self.original.native_extent(relation)
    }
    fn text_kinds(&self) -> &[TextCarriage] {
        self.original.text_kinds()
    }
}

#[test]
fn hosted_rows() {
    let shape = crate::test_dispatch::numeric_shape(1);
    let original = TestTable::from_rows(&shape, &[&[2], &[1]]);
    let plain = test_streams::all_selected();
    let mut worker = test_worker::restore_graph(
        crate::builder::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (&plain, &[PlanInput::Hosted(0.into())]),
            (&plain, &[test_streams::node(0)]),
        ],
        &[shape],
        Vec::new(),
        Off,
    )
    .unwrap();
    worker.input.hosted.push(original);
    worker.input.closed = true;
    let mut source = Host {
        original: &mut worker.input,
        frontier: HeldRows::Withheld(7.into()),
        calls: Cell::new(0),
    };
    for _ in 0..2_u8 {
        file_run::new(&mut worker.worker, &mut source, &mut worker.context)
            .run(&worker.plan, 1.into())
            .unwrap();
    }
    let NodeTable::Materialized(rows) = worker.worker.table(1.into()) else {
        panic!("missing host rows")
    };
    assert_eq!(rows.rows_as_words(), [vec![2], vec![1]]);
    crate::cases::check(
        HELD,
        "hosted_rows_are_read_once_in_order",
        &1,
        &source.calls.get(),
    );
}

fn frontier(held: HeldRows<TestTable>, shape: &Shape) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let place = FrontierPlace {
        rule: 0.into(),
        input: 0.into(),
    };
    let mut worker = test_worker::restore(
        crate::builder::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &test_streams::all_selected(),
        [PlanInput::Frontier(place)],
        std::slice::from_ref(shape),
        Vec::new(),
        Off,
    )?;
    worker.input.closed = true;
    let mut host = Host {
        original: &mut worker.input,
        frontier: held,
        calls: Cell::new(0),
    };
    file_run::new(&mut worker.worker, &mut host, &mut worker.context)
        .run(&worker.plan, 0.into())?;
    match worker.worker.table(0.into()) {
        NodeTable::Materialized(rows) => Ok(rows.rows_as_words()),
        NodeTable::Empty => Ok(Vec::new()),
        NodeTable::Absent => Err(OperatorFault::NotRun),
    }
}
#[test]
fn held_and_withheld_values() {
    let shape = crate::test_dispatch::numeric_shape(0);
    let one = TestTable::from_rows(&shape, &[&[]]);
    crate::cases::check(
        VALUE,
        "held_rows_answer_their_table",
        &Ok(vec![Vec::new()]),
        &frontier(HeldRows::Held(one), &shape),
    );
    let withheld = frontier(HeldRows::Withheld(7.into()), &shape);
    crate::cases::check(
        VALUE,
        "withheld_rows_answer_the_engine_s_token",
        &Err(OperatorFault::Withheld(7.into())),
        &withheld,
    );
    crate::cases::check(
        HELD,
        "a_withheld_input_faults_with_its_token",
        &Err(OperatorFault::Withheld(7.into())),
        &withheld,
    );
    assert_eq!(
        frontier(HeldRows::Held(TestTable::from_rows(&shape, &[])), &shape),
        Ok(vec![])
    );
}

#[test]
fn rows_by_key() {
    // The caller lowers binding maps to the column order required by Rows.
    let keys = ["a", "b"];
    let tables = [[("b", "b"), ("a", "a")], [("b", "b"), ("a", "b")]];
    let shared: SharedRows = RowsArguments {
        columns: keys.map(|key| key.to_owned().into()).to_vec(),
        rows: tables
            .iter()
            .map(|fields| ConstantRow {
                cells: keys
                    .iter()
                    .map(|key| {
                        fields
                            .iter()
                            .find(|(field, _)| field == key)
                            .unwrap()
                            .1
                            .to_owned()
                            .into()
                    })
                    .collect(),
            })
            .collect(),
    }
    .into();
    let unchanged = shared.as_ref();
    assert!(std::ptr::eq(unchanged, shared.clone().as_ref()));
    assert_eq!(unchanged.rows.len(), tables.len());
    assert_eq!(
        unchanged
            .columns
            .iter()
            .map(AsRef::<str>::as_ref)
            .collect::<Vec<_>>(),
        keys
    );
    let literal = OperatorCall::Rows(shared);
    let mut worker = test_worker::restore(
        crate::builder::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &literal,
        [],
        &[],
        Vec::new(),
        Off,
    )
    .unwrap();
    worker.input.closed = true;
    let declared = PreparedNode::from((&worker.plan, 0.into())).shape.as_ref();
    assert_eq!(
        declared
            .iter()
            .map(|column| column.name.as_ref())
            .collect::<Vec<_>>(),
        keys
    );
    let rows = test_streams::output(&mut worker, 0)
        .unwrap()
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|word| test_streams::text(&mut worker, word))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    crate::cases::check(
        HELD,
        "rows_answer_the_bound_tables_in_key_order",
        &vec![
            vec![b"a".to_vec(), b"b".to_vec()],
            vec![b"b".to_vec(), b"b".to_vec()],
        ],
        &rows,
    );
}

const BOUND_SCAN: &str = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/scan_bound/item_test.rs";
const FACT_SCAN: &str = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/scan_facts/item_test.rs";
const NODE_SCAN: &str = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/scan_node/item_test.rs";
#[test]
fn scans_only_the_requested_source() -> Result<(), OperatorFault> {
    let shape = crate::test_dispatch::numeric_shape(1);
    let rows = vec![vec![5], vec![2]];
    let supplied = TestTable::from_rows(&shape, &[&[5], &[2]]);
    crate::cases::check(
        BOUND_SCAN,
        "a_filter_of_a_frontier_entry_runs_it",
        &rows,
        &frontier(HeldRows::Held(supplied.clone()), &shape)?,
    );
    let scan = test_streams::all_selected();
    for (source, group, label) in [
        (
            PlanInput::Relation(0.into()),
            FACT_SCAN,
            "a_filter_of_a_relation_runs_it",
        ),
        (
            PlanInput::Hosted(0.into()),
            BOUND_SCAN,
            "a_scan_of_the_host_s_rows_runs_it",
        ),
    ] {
        let mut worker = test_worker::restore(
            crate::builder::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            &scan,
            [source],
            std::slice::from_ref(&shape),
            vec![supplied.clone()],
            Off,
        )?;
        worker.input.hosted.push(supplied.clone());
        let mut trace = Observed {
            input: &mut worker.input,
            reads: RefCell::default(),
            fills: Vec::new(),
            external: Cell::default(),
            supply: Supply::All,
        };
        file_run::new(&mut worker.worker, &mut trace, &mut worker.context)
            .run(&worker.plan, worker.node)?;
        let NodeTable::Materialized(table) = worker.worker.table(worker.node) else {
            panic!("source rows expected")
        };
        assert_eq!(table.rows_as_words(), rows);
        if matches!(source, PlanInput::Hosted(_)) {
            crate::cases::check(
                group,
                label,
                &(1, Vec::new()),
                &(trace.external.get(), trace.reads.into_inner()),
            );
        } else {
            crate::cases::check(group, label, &vec![0], &trace.fills);
            crate::cases::check(
                NODE_SCAN,
                "a_filter_of_a_relation_does_not_run_it",
                &(0, vec![0]),
                &(trace.external.get(), trace.reads.into_inner()),
            );
        }
    }
    verify_seeded(&shape, &supplied, rows)
}

fn verify_seeded(
    shape: &Shape,
    supplied: &TestTable,
    rows: Vec<Vec<u64>>,
) -> Result<(), OperatorFault> {
    let scan = test_streams::all_selected();
    let append = test_streams::extend(vec![("new", number(8))]);
    for (call, expected) in [(&scan, rows), (&append, vec![vec![5, 8], vec![2, 8]])] {
        let mut worker = test_worker::restore_graph(
            crate::builder::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            &[
                (&scan, &[PlanInput::Relation(0.into())]),
                (call, &[test_streams::node(0)]),
            ],
            std::slice::from_ref(shape),
            vec![supplied.clone()],
            Off,
        )?;
        worker.worker.seed(0.into(), supplied.clone());
        let mut trace = Observed {
            input: &mut worker.input,
            reads: RefCell::default(),
            fills: Vec::new(),
            external: Cell::default(),
            supply: Supply::Refuse(0.into()),
        };
        file_run::new(&mut worker.worker, &mut trace, &mut worker.context)
            .run(&worker.plan, worker.node)?;
        let NodeTable::Materialized(table) = worker.worker.table(worker.node) else {
            panic!("cached source expected")
        };
        assert_eq!(table.rows_as_words(), expected);
        if matches!(call, OperatorCall::Select(_)) {
            crate::cases::check(
                BOUND_SCAN,
                "a_filter_of_a_node_does_not_run_it",
                &0,
                &trace.external.get(),
            );
        } else {
            crate::cases::check(
                NODE_SCAN,
                "an_extension_of_a_node_runs_it",
                &expected,
                &table.rows_as_words(),
            );
            crate::cases::check(
                FACT_SCAN,
                "an_extension_of_a_node_does_not_run_it",
                &Vec::<u32>::new(),
                &trace.reads.into_inner(),
            );
        }
    }
    Ok(())
}

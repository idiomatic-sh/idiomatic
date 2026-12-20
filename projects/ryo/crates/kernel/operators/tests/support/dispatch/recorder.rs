//! Run and observe the physical operator selected for historical inputs.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::operands::types::CountedRows;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::GroupCountArguments;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::UnionArguments;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::PlanInput;
use crate::prepare::types::PreparedProgram;
use crate::run::types::FileBuffers;
use crate::run::types::NodeTable;
use crate::steps::types::PlanNodeId;
use crate::stop_file::interface::StopFileServicePort;
use crate::stops::interface::StopsServicePort;
use crate::stops::types::StopAnswer;
use crate::test_tables::{PORTS, PortCall, Store, TestTable};
use crate::test_worker::{Inputs, Work};
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, Off};
use ryo_operators::file_run::interface::FileSessionServicePort as _;
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::scalar_bindings::interface::ScalarBindingsServicePort as _;
use ryo_operators::scalar_selection::interface::ScalarSelectionServicePort;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::io::Write as _;
use std::process::Command;
use std::sync::Arc;

/// Run an authored rowset against separately numbered hosted populations.
pub(crate) fn hosted_rowset(
    call: &OperatorCall,
    populations: &[(usize, &[&[u64]])],
) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let shapes = populations
        .iter()
        .map(|(width, _)| numeric_shape(*width))
        .collect::<Vec<_>>();
    let tables = populations
        .iter()
        .zip(&shapes)
        .map(|((_, rows), shape)| TestTable::from_rows(shape, rows))
        .collect();
    let sources =
        (0..u32::try_from(populations.len()).unwrap()).map(|n| PlanInput::Hosted(n.into()));
    let mut work = crate::test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        call,
        sources,
        &shapes,
        vec![],
        Off,
    )?;
    work.input.hosted = tables;
    match crate::test_worker::execute(&mut work)? {
        NodeTable::Materialized(table) => Ok(table.rows_as_words()),
        NodeTable::Empty => Ok(vec![]),
        NodeTable::Absent => Err(OperatorFault::NotRun),
    }
}

/// Schema with one numbered column per input field.
pub(crate) fn numeric_shape(width: usize) -> Shape {
    Shape::from(
        (0..width)
            .map(|column| ShapeColumn {
                name: column.to_string().into(),
                kind: CellKind::Number,
            })
            .collect::<Vec<_>>(),
    )
}

/// Execute a captured physical lowering and verify its output before inspecting its kernel point.
pub(crate) fn entered_kernel(
    call: &OperatorCall,
    populations: &[(&Shape, &[&[u64]])],
    expected: &[&[u64]],
    point: &str,
) -> Result<bool, OperatorFault> {
    let recorder = Recorder::default();
    let tables = populations
        .iter()
        .map(|(shape, rows)| TestTable::from_rows(shape, rows))
        .collect();
    let shapes = populations
        .iter()
        .map(|(shape, _)| (*shape).clone())
        .collect::<Vec<_>>();
    let sources = (0..u32::try_from(populations.len()).expect("fixture relation count"))
        .map(|id| PlanInput::Relation(id.into()));
    let mut worker = crate::test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        call,
        sources,
        &shapes,
        tables,
        recorder.clone(),
    )?;
    match crate::test_worker::execute(&mut worker)? {
        NodeTable::Materialized(table) => assert_eq!(
            table.rows_as_words(),
            expected,
            "materialized kernel output"
        ),
        NodeTable::Empty => {
            assert!(expected.is_empty(), "kernel unexpectedly returned no rows");
        }
        NodeTable::Absent => return Err(OperatorFault::NotRun),
    }
    let snapshot = recorder
        .snapshot()
        .expect("worker closed each instrumentation span");
    Ok(snapshot
        .threads
        .get(&std::thread::current().id())
        .expect("worker thread was observed")
        .points
        .contains_key(point))
}

/// Observe the competing union using distinct values on each side.
pub(crate) fn union_entered(point: &str) -> Result<bool, OperatorFault> {
    let shape = numeric_shape(1);
    let union = OperatorCall::Union(UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    entered_kernel(
        &union,
        &[(&shape, &[&[3]]), (&shape, &[&[7]])],
        &[&[3], &[7]],
        point,
    )
}

/// Observe projection on a duplicate input and verify first-occurrence behavior.
pub(crate) fn project_entered(point: &str) -> Result<bool, OperatorFault> {
    entered_kernel(
        &crate::test_streams::project(&["0"]),
        &[(&numeric_shape(1), &[&[3], &[3], &[7]])],
        &[&[3], &[7]],
        point,
    )
}
/// Observe group counting on the same input; its repeated key contributes twice.
pub(crate) fn group_entered(point: &str) -> Result<bool, OperatorFault> {
    let call = OperatorCall::GroupCount(GroupCountArguments {
        from: 0.into(),
        keys: vec!["0".to_owned().into()],
        count: "count".to_owned().into(),
        distinct: CountedRows::Every,
    });
    entered_kernel(
        &call,
        &[(&numeric_shape(1), &[&[3], &[3], &[7]])],
        &[&[3, 2], &[7, 1]],
        point,
    )
}
/// Observe extension independently of filtering and projection.
pub(crate) fn extend_entered(point: &str) -> Result<bool, OperatorFault> {
    entered_kernel(
        &crate::test_streams::extend(vec![("extra", crate::test_streams::number(5))]),
        &[(&numeric_shape(1), &[&[3], &[7]])],
        &[&[3, 5], &[7, 5]],
        point,
    )
}

/// Publish the checked historical input and case name to the suite's receipt stream.
pub(crate) fn report_case(origin: &str, label: &str) {
    writeln!(std::io::stderr().lock(), "OP_CASE\t{origin}\t{label}")
        .expect("write checked operator case");
}

/// Re-run one worker oracle in processes with all original switches set and with all removed.
pub(crate) fn verify_worker_switches(qualification: &str) {
    let binary = std::env::current_exe().unwrap();
    for enabled in [false, true] {
        let mut run = Command::new(&binary);
        let _configured = run.args(["--exact", qualification]);
        for flag in [
            "VEC_OLD_SELECT",
            "VEC_OLD_UNION",
            "VEC_OLD_ANTIJOIN",
            "VEC_OLD_EMPTYSEL",
        ] {
            let _flag = if enabled {
                run.env(flag, "1")
            } else {
                run.env_remove(flag)
            };
        }
        let output = run.output().unwrap();
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "switches {enabled}: {stdout}"
        );
    }
}

/// Run the restored public plan with physical table tracing enabled. The driver
/// must be opened through the table port and read through its borrowed cursors.
pub(crate) fn execute_with_driver_cursors(
    kit: impl Instruments,
    work: Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>>,
) -> Result<NodeTable<TestTable>, OperatorFault> {
    let address = Arc::as_ptr(work.input.tables[0].as_ref()).addr();
    let mut buffers = traced(&work.worker, kit);
    let mut input = Inputs::<_, true>::from(work.input);
    let mut context = work.context;
    let _old = PORTS.replace(Some(Vec::new()));
    let result = buffers.file()(&mut input, &mut context).run(&work.plan, work.node);
    let calls = PORTS.take().expect("started physical reader trace");
    result?;
    assert!(
        calls.contains(&PortCall::Read(address)),
        "driver never opened: {calls:?}"
    );
    assert!(
        !calls.contains(&PortCall::Cell(address)),
        "per-row driver port calls: {calls:?}"
    );
    Ok(buffers.table(work.node))
}

/// Default-independent policy for measuring the decisions made within the frame.
pub(crate) struct Proceed<P, F>(pub(crate) P, pub(crate) F);
impl<
    S: WorkerTablesServicePort,
    Prefix: PrefixServicePort,
    F: ScalarSelectionServicePort + Send + Sync,
> StopsServicePort<S> for Proceed<Prefix, F>
{
    type Selection = F;
    type Prefix = Prefix;
    fn prefix(&self) -> &Self::Prefix {
        &self.0
    }
    type Decision = Self;
    fn decision(&self) -> &Self {
        self
    }
    type File<'a, P, R>
        = AlwaysProceed<'a, F>
    where
        Self: 'a,
        S: 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}
pub(crate) struct AlwaysProceed<'a, F> {
    _selection: &'a F,
}
impl<'a, F, Prefix, M, S: WorkerTablesServicePort, P, R>
    From<(
        &'a Proceed<Prefix, F>,
        &'a M,
        FrameLoan<&'a mut FileBuffers<S>>,
        &'a P,
        &'a mut R,
    )> for AlwaysProceed<'a, F>
{
    fn from(
        (policy, _, _, _, _): (
            &'a Proceed<Prefix, F>,
            &'a M,
            FrameLoan<&'a mut FileBuffers<S>>,
            &'a P,
            &'a mut R,
        ),
    ) -> Self {
        Self {
            _selection: &policy.1,
        }
    }
}
impl<F: ScalarSelectionServicePort> StopFileServicePort for AlwaysProceed<'_, F> {
    type Selection = F;
    fn stopped(&mut self, _: &PreparedProgram, _: PlanNodeId) -> StopAnswer {
        StopAnswer::Proceed
    }
}

/// Keep the selected prefix lookup while tracing a fresh store's physical reads.
pub(crate) fn traced<I>(
    worker: &impl RunServicePort<Store>,
    kit: I,
) -> impl RunServicePort<Store<true>>
where
    I: Instruments,
{
    let kernels = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), kit.clone());
    let stops = ryo_operators::stops::factory::new(
        ryo_operators::stops::concepts::decision::factory::new(
            crate::run_factory::evaluation(kernels.selected_functions().clone(), &kit),
            ryo_operators::stops::concepts::sets::factory::new(kit.clone()),
            kit.clone(),
        ),
        worker.prefix().clone(),
        &kit,
    );
    crate::run::factory::new(
        crate::run_driver::factory::new(
            kernels,
            stops,
            crate::run::concepts::node_publication::factory::new(
                kit.clone(),
                crate::run::concepts::worker_recipe::factory::new(
                    kit.clone(),
                    crate::run::concepts::writers::factory::new(kit.clone()),
                ),
            ),
            crate::fact_selection::factory::new(
                kit.clone(),
                ryo_operators::write_policy::factory::new,
            ),
            kit.clone(),
        ),
        crate::frame_owner::factory::new(
            Store::<true>::default(),
            kit,
            ryo_operators::write_policy::factory::new,
        ),
        crate::file_run::factory::new,
    )
}

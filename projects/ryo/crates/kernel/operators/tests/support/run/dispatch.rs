//! Run and observe the physical operator selected for historical inputs.

/// Run an authored rowset against separately numbered hosted populations.
pub(crate) fn hosted_rowset(
    call: &crate::OperatorCall,
    populations: &[(usize, &[&[u64]])],
) -> Result<Vec<Vec<u64>>, crate::OperatorFault> {
    let shapes = populations
        .iter()
        .map(|(width, _)| numeric_shape(*width))
        .collect::<Vec<_>>();
    let tables = populations
        .iter()
        .zip(&shapes)
        .map(|((_, rows), shape)| crate::test_tables::TestTable::from_rows(shape, rows))
        .collect();
    let sources =
        (0..u32::try_from(populations.len()).unwrap()).map(|n| crate::PlanInput::Hosted(n.into()));
    let mut work = crate::test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(instrumentation::Off),
        call,
        sources,
        &shapes,
        vec![],
        instrumentation::Off,
    )?;
    work.input.hosted = tables;
    match crate::test_worker::execute(&mut work)? {
        crate::NodeTable::Materialized(table) => Ok(table.rows_as_words()),
        crate::NodeTable::Empty => Ok(vec![]),
        crate::NodeTable::Absent => Err(crate::OperatorFault::NotRun),
    }
}

/// Schema with one numbered column per input field.
pub(crate) fn numeric_shape(width: usize) -> ryo_table::table::schema::Shape {
    ryo_table::table::schema::Shape::from(
        (0..width)
            .map(|column| ryo_table::table::types::ShapeColumn {
                name: column.to_string().into(),
                kind: ryo_table::table::types::CellKind::Number,
            })
            .collect::<Vec<_>>(),
    )
}

/// Execute a captured physical lowering and verify its output before inspecting its kernel point.
pub(crate) fn entered_kernel(
    call: &crate::OperatorCall,
    populations: &[(&ryo_table::table::schema::Shape, &[&[u64]])],
    expected: &[&[u64]],
    point: &str,
) -> Result<bool, crate::OperatorFault> {
    let recorder = instrumentation::recording::Recorder::default();
    let tables = populations
        .iter()
        .map(|(shape, rows)| crate::test_tables::TestTable::from_rows(shape, rows))
        .collect();
    let shapes = populations
        .iter()
        .map(|(shape, _)| (*shape).clone())
        .collect::<Vec<_>>();
    let sources = (0..u32::try_from(populations.len()).expect("fixture relation count"))
        .map(|id| crate::PlanInput::Relation(id.into()));
    let mut worker = crate::test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(instrumentation::Off),
        call,
        sources,
        &shapes,
        tables,
        recorder.clone(),
    )?;
    match crate::test_worker::execute(&mut worker)? {
        crate::NodeTable::Materialized(table) => assert_eq!(
            table.rows_as_words(),
            expected,
            "materialized kernel output"
        ),
        crate::NodeTable::Empty => {
            assert!(expected.is_empty(), "kernel unexpectedly returned no rows");
        }
        crate::NodeTable::Absent => return Err(crate::OperatorFault::NotRun),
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
pub(crate) fn union_entered(point: &str) -> Result<bool, crate::OperatorFault> {
    let shape = numeric_shape(1);
    let union = crate::OperatorCall::Union(crate::UnionArguments {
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
pub(crate) fn project_entered(point: &str) -> Result<bool, crate::OperatorFault> {
    entered_kernel(
        &crate::test_streams::project(&["0"]),
        &[(&numeric_shape(1), &[&[3], &[3], &[7]])],
        &[&[3], &[7]],
        point,
    )
}
/// Observe group counting on the same input; its repeated key contributes twice.
pub(crate) fn group_entered(point: &str) -> Result<bool, crate::OperatorFault> {
    let call = crate::OperatorCall::GroupCount(crate::GroupCountArguments {
        from: 0.into(),
        keys: vec!["0".to_owned().into()],
        count: "count".to_owned().into(),
        distinct: crate::CountedRows::Every,
    });
    entered_kernel(
        &call,
        &[(&numeric_shape(1), &[&[3], &[3], &[7]])],
        &[&[3, 2], &[7, 1]],
        point,
    )
}
/// Observe extension independently of filtering and projection.
pub(crate) fn extend_entered(point: &str) -> Result<bool, crate::OperatorFault> {
    entered_kernel(
        &crate::test_streams::extend(vec![("extra", crate::test_streams::number(5))]),
        &[(&numeric_shape(1), &[&[3], &[7]])],
        &[&[3, 5], &[7, 5]],
        point,
    )
}

/// Publish the checked historical input and case name to the suite's receipt stream.
pub(crate) fn report_case(origin: &str, label: &str) {
    use std::io::Write as _;
    writeln!(std::io::stderr().lock(), "OP_CASE\t{origin}\t{label}")
        .expect("write checked operator case");
}

/// Re-run one worker oracle in processes with all original switches set and with all removed.
pub(crate) fn verify_worker_switches(qualification: &str) {
    let binary = std::env::current_exe().unwrap();
    for enabled in [false, true] {
        let mut run = std::process::Command::new(&binary);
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
pub(crate) fn execute_with_driver_cursors<I>(
    work: crate::test_worker::Work<
        I,
        impl ryo_tree::tree_read::interface::TreeReadServicePort,
        impl ryo_symbols::intern::interface::InternServicePort,
        impl ryo_operators::prefix::interface::PrefixServicePort,
    >,
) -> Result<crate::NodeTable<crate::test_tables::TestTable>, crate::OperatorFault>
where
    I: instrumentation::Instruments,
{
    use crate::Run as _;
    use crate::test_tables::{PORTS, PortCall, Store};
    let address = std::sync::Arc::as_ptr(work.input.tables[0].as_ref()).addr();
    let mut buffers = crate::FileBuffers::from(Store::<true>::default());
    let mut input = crate::test_worker::Inputs::<_, true>::from(work.input);
    let mut context = work.context;
    let _old = PORTS.replace(Some(Vec::new()));
    let result = work.driver.run(
        &work.plan,
        work.node,
        &mut buffers,
        &mut input,
        &mut context,
    );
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
    Ok(crate::run::service::table(&buffers, work.node))
}

/// Default-independent policy for measuring the decisions made within the frame.
pub(crate) struct Proceed<P>(pub(crate) P);
impl<P> crate::ScalarFamily for Proceed<P> {
    type Selection = crate::FunctionItems;
}
impl<
    S: ryo_table::worker_tables::interface::WorkerTablesServicePort,
    Prefix: ryo_operators::prefix::interface::PrefixServicePort,
> crate::Stops<S> for Proceed<Prefix>
{
    type Prefix = Prefix;
    fn prefix(&self) -> &Self::Prefix {
        &self.0
    }
    fn stopped<P, R>(
        &self,
        _: &crate::PreparedProgram,
        _: crate::PlanNodeId,
        _: &mut crate::FileBuffers<S>,
        _: &mut P,
        _: &mut R,
    ) -> crate::StopAnswer
    where
        P: crate::PlanInputs<S>,
        R: crate::Resources,
    {
        crate::StopAnswer::Proceed
    }
}

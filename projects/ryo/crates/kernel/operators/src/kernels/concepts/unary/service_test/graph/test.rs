//! Verify each graph operation with independently observable output.
use crate::kernels::concepts::closure_kernel::interface::ClosureKernelServicePort as _;
use crate::kernels::concepts::cycles_kernel::interface::CyclesKernelServicePort as _;
use crate::kernels::concepts::follow_kernel::interface::FollowKernelServicePort as _;
use crate::kernels::concepts::graph_traversal::interface::GraphTraversalServicePort;
use crate::kernels::concepts::unary_binding::types::UnaryScratch;
use crate::kernels::schema::{Destinations, Endpoints};
use crate::operands::types::EdgeKeys;
use crate::operator_catalog::errors::NoColumnNamedFault;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::operator_catalog::types::{CyclesArguments, EdgeArguments};
use crate::run::types::FileBuffers;
use crate::test_operations;
use crate::test_tables::{Store, TestTable, TestWriter};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;
use ryo_table::table_write::interface::TableWriteServicePort as _;

fn check<'scan>(service: &mut impl GraphTraversalServicePort<'scan>, shape: &Shape) {
    let start = "0".to_owned().into();
    let end = "1".to_owned().into();
    let absent = "missing".to_owned().into();
    let endpoints = Endpoints {
        start: &start,
        end: &end,
    };
    let invalid = Endpoints {
        start: &start,
        end: &absent,
    };
    let missing = NoColumnNamedFault {
        name: absent.clone(),
        shape: shape.clone(),
    };
    assert_eq!(
        service.reach(invalid, &[], shape, Destinations::Reachable),
        Err(OperatorFault::NoColumnNamed(Box::new(missing.clone())))
    );
    assert_eq!(
        service.reach(endpoints, &[], shape, Destinations::Reachable),
        Ok(())
    );
    assert_eq!(
        service.cyclic_vertices(invalid, shape),
        Err(OperatorFault::NoColumnNamed(Box::new(missing)))
    );
    assert_eq!(service.cyclic_vertices(endpoints, shape), Ok(()));
}

#[test]
fn empty_graph_validates_both_endpoints_before_finishing_without_rows() {
    let shape = crate::test_dispatch::numeric_shape(2);
    let table = TestTable::from_rows(&shape, &[]);
    let mut file = test_operations::workload(OperatorName::Closure, 0, Off)
        .unwrap()
        .context;
    let owner = crate::kernels::concepts::unary_binding::service_test::worker(
        crate::kernel_fixture::symbols(Off),
        Off,
    );
    let mut writer = TestWriter::new(&shape);
    let mut worker = FileBuffers::from(Store::<false>::default());
    check(
        &mut super::super::super::factory::new(
            &owner,
            &table.reader(),
            &mut file,
            &mut writer,
            UnaryScratch::from(&mut worker.scratch),
        ),
        &shape,
    );
    assert_eq!(writer.finish().rows_as_words(), Vec::<Vec<u64>>::new());
}

fn check_recovery<'scan>(
    service: &mut impl GraphTraversalServicePort<'scan>,
    shape: &Shape,
    destinations: Option<Destinations>,
) {
    let start = "0".to_owned().into();
    let end = "1".to_owned().into();
    let absent = "missing".to_owned().into();
    let endpoints = Endpoints {
        start: &start,
        end: &end,
    };
    let invalid = Endpoints {
        start: &start,
        end: &absent,
    };
    let missing = OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
        name: absent.clone(),
        shape: shape.clone(),
    }));
    if let Some(mode) = destinations {
        assert_eq!(service.reach(invalid, &[], shape, mode), Err(missing));
        assert_eq!(service.reach(endpoints, &[], shape, mode), Ok(()));
    } else {
        assert_eq!(service.cyclic_vertices(invalid, shape), Err(missing));
        assert_eq!(service.cyclic_vertices(endpoints, shape), Ok(()));
    }
}

#[test]
fn graph_invocations_recover_after_invalid_endpoints_without_partial_rows() {
    let shape = crate::test_dispatch::numeric_shape(2);
    let table = TestTable::from_rows(&shape, &[&[1, 2], &[2, 3], &[3, 3]]);
    let mut file = test_operations::workload(OperatorName::Closure, 3, Off)
        .unwrap()
        .context;
    let owner = crate::kernels::concepts::unary_binding::service_test::worker(
        crate::kernel_fixture::symbols(Off),
        Off,
    );
    let mut worker = FileBuffers::from(Store::<false>::default());
    let reachable = [[1, 2], [1, 3], [2, 3], [3, 3]];
    for (mode, expected) in [
        (Some(Destinations::Reachable), reachable.as_slice()),
        (Some(Destinations::Fixed), &[[1, 3], [2, 3], [3, 3]]),
        (None, &[[3, 3]]),
        (Some(Destinations::Reachable), reachable.as_slice()),
    ] {
        let mut writer = TestWriter::new(&shape);
        check_recovery(
            &mut super::super::super::factory::new(
                &owner,
                &table.reader(),
                &mut file,
                &mut writer,
                UnaryScratch::from(&mut worker.scratch),
            ),
            &shape,
            mode,
        );
        assert_eq!(writer.finish().rows_as_words(), expected, "{mode:?}");
    }
}

#[test]
fn partitioned_closure_does_not_follow_another_groups_edges() {
    let shape = crate::test_dispatch::numeric_shape(3);
    let table = TestTable::from_rows(&shape, &[&[1, 2, 7], &[2, 3, 8], &[2, 2, 7]]);
    let mut file = test_operations::workload(OperatorName::Closure, 3, Off)
        .unwrap()
        .context;
    let owner = crate::kernels::concepts::unary_binding::service_test::worker(
        crate::kernel_fixture::symbols(Off),
        Off,
    );
    let mut worker = FileBuffers::from(Store::<false>::default());
    let mut writer = TestWriter::new(&shape);
    let args = EdgeArguments {
        edges: 0.into(),
        source: "0".to_owned().into(),
        destination: "1".to_owned().into(),
        keys: EdgeKeys::Written(vec!["2".to_owned().into()]),
    };
    assert_eq!(
        super::super::super::factory::new(
            &owner,
            &table.reader(),
            &mut file,
            &mut writer,
            UnaryScratch::from(&mut worker.scratch)
        )
        .closure(&args, &shape),
        Ok(())
    );
    assert_eq!(
        writer.finish().rows_as_words(),
        [[7, 1, 2], [8, 2, 3], [7, 2, 2]]
    );
}

struct RefuseTraversal<'a>(&'a Recorder);
impl<'a> GraphTraversalServicePort<'a> for RefuseTraversal<'a> {
    type Kit = Recorder;
    fn graph_observer(&self) -> &'a Recorder {
        self.0
    }
    fn reach(
        &mut self,
        endpoints: Endpoints<'_>,
        partitions: &[ColumnName],
        shape: &Shape,
        destinations: Destinations,
    ) -> Result<(), OperatorFault> {
        assert_eq!(endpoints.start.as_ref(), "0");
        assert_eq!(endpoints.end.as_ref(), "1");
        assert_eq!(partitions, &[ColumnName::from("2".to_owned())]);
        assert_eq!(shape, &crate::test_dispatch::numeric_shape(3));
        match destinations {
            Destinations::Reachable => Err(OperatorFault::MissingInput),
            Destinations::Fixed => Err(OperatorFault::WrongBinding),
        }
    }
    fn cyclic_vertices(
        &mut self,
        endpoints: Endpoints<'_>,
        shape: &Shape,
    ) -> Result<(), OperatorFault> {
        assert_eq!(endpoints.start.as_ref(), "0");
        assert_eq!(endpoints.end.as_ref(), "1");
        assert_eq!(shape, &crate::test_dispatch::numeric_shape(3));
        Err(OperatorFault::ShapeMismatch)
    }
}

#[test]
fn graph_items_dispatch_to_an_independent_traversal_and_return_its_faults() {
    let kit = Recorder::default();
    let mut selected = RefuseTraversal(&kit);
    let shape = crate::test_dispatch::numeric_shape(3);
    let args = EdgeArguments {
        edges: 0.into(),
        source: "0".to_owned().into(),
        destination: "1".to_owned().into(),
        keys: EdgeKeys::Written(vec!["2".to_owned().into()]),
    };
    assert_eq!(
        selected.closure(&args, &shape),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        selected.follow(&args, &shape),
        Err(OperatorFault::WrongBinding)
    );
    let cycles = CyclesArguments {
        edges: args.edges,
        source: args.source,
        destination: args.destination,
    };
    assert_eq!(
        selected.cycles(&cycles, &shape),
        Err(OperatorFault::ShapeMismatch)
    );
    let snapshot = kit.snapshot().expect("all graph spans closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    for item in ["closure", "follow", "cycles"] {
        let point =
            format!("ryo_operators::operator_catalog::collections::operators::{item}::item::run");
        assert_eq!(points[point.as_str()].calls, 1);
    }
}

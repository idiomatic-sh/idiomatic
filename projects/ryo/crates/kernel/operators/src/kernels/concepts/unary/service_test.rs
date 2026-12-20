//! Verify unary relational, aggregation, and text kernels execute on worker buffers.
use super::interface::UnaryServicePort;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::recipe::types::{BoundOperation, RecipeScope, StepRecipe};
use crate::kernels::concepts::unary_binding::types::{UnaryContext, UnaryScratch};
use crate::kernels::schema::GraphScratch;
use crate::operands::types::FileDomain;
use crate::run::concepts::row_groups::schema::DistinctRows;
use crate::test_tables::{TestTable, TestWriter};
use crate::test_worker::Context;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName, operator_catalog::types::ProjectArguments,
    run::types::NodeTable, run::types::RunPhase, test_operations, test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowBuffer;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_read::interface::TableReadServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use std::collections::BTreeMap;
use std::ptr;

mod columns;
mod dispatch;
mod graph;
mod transform;

#[test]
fn runs_unary_kernels_end_to_end() {
    for name in [
        OperatorName::Project,
        OperatorName::Extend,
        OperatorName::GroupCount,
        OperatorName::Closure,
        OperatorName::Cycles,
        OperatorName::Words,
    ] {
        let mut work = test_operations::workload(name, 4, Off).expect("unary workload builds");
        let output = test_worker::execute(&mut work).expect("unary executes");
        assert!(matches!(
            output,
            NodeTable::Materialized(_) | NodeTable::Empty
        ));
    }
}

#[test]
fn execute_unary_preserves_rows_or_fault_across_service_spans() {
    for outcome in ["Succeeded", "Failed"] {
        let kit = Recorder::default();
        let mut work = test_operations::workload(OperatorName::Words, 1, kit.clone()).unwrap();
        if outcome == "Failed" {
            work.context.dictionary =
                crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
            let id = work
                .context
                .dictionaries
                .intern(&mut work.context.dictionary, [0xff].as_slice().into());
            assert_eq!(u32::from(id), 0);
            assert!(matches!(
                test_worker::execute(&mut work),
                Err(OperatorFault::SourceNotText)
            ));
            assert!(matches!(work.worker.table(work.node), NodeTable::Absent));
        } else {
            let NodeTable::Materialized(output) = test_worker::execute(&mut work).unwrap() else {
                panic!("one input spelling produces three words");
            };
            assert_eq!(
                output.rows_as_words(),
                [
                    [0, 0, 1, 0, 0, 0, 7, 0, 0, 0, 1],
                    [0, 0, 1, 0, 0, 0, 7, 0, 0, 0, 2],
                    [0, 0, 1, 0, 0, 0, 7, 0, 0, 0, 3],
                ]
            );
        }
        let snapshot = kit.snapshot().expect("all worker spans closed");
        let points = &snapshot.threads[&std::thread::current().id()].points;
        for name in [
            "ryo_operators::kernels::concepts::kernel_execution::service::execute",
            "ryo_operators::kernels::concepts::execute::service::run_unary",
            "ryo_operators::kernels::concepts::unary::service::execute_unary",
        ] {
            assert_eq!(points[name].calls, 1);
            assert_eq!(points[name].outcomes[outcome], 1);
        }
        assert_eq!(
            points["ryo_operators::operator_catalog::collections::operators::words::item::run"]
                .calls,
            1
        );
    }
}

#[test]
fn bound_project_keeps_first_rows_and_refuses_incompatible_modes() {
    let shape: Shape = vec![ShapeColumn {
        name: "key".to_owned().into(),
        kind: CellKind::Number,
    }]
    .into();
    let table = TestTable::from_rows(&shape, &[&[7], &[7], &[4]]);
    let dictionaries = crate::kernel_fixture::symbols(Off);
    let mut file = Context {
        dictionary: dictionaries.layer(&FrozenDictionary::default()),
        dictionaries: dictionaries.clone(),
        rendered: BTreeMap::new(),
        bytes: vec![],
    };
    let kit = Recorder::default();
    let owner =
        crate::kernels::concepts::unary_binding::service_test::worker(dictionaries, kit.clone());
    let mut writer = TestWriter::new(&shape);
    let mut numbers = RowBuffer::default();
    let source = table.reader();
    check(
        &mut super::factory::new(
            &owner,
            &source,
            &mut file,
            &mut writer,
            UnaryScratch {
                graph: &mut GraphScratch::default(),
                projected: &mut DistinctRows::default(),
                numbers: &mut numbers,
            },
        ),
        &shape,
        &owner,
        &source,
    );
    assert_eq!(numbers.0.as_slice(), &[0.into(), 2.into()]);
    assert_eq!(writer.finish().rows_as_words(), vec![vec![7], vec![4]]);
    let snapshot = kit.snapshot().expect("all spans completed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_operators::operator_catalog::collections::operators::project::item::project"]
            .calls,
        1
    );
    assert_eq!(
        points["ryo_operators::kernels::concepts::unary::service::execute_unary"].calls,
        2
    );
}

fn check<'scan, W, S>(
    service: &mut impl UnaryServicePort<'scan, Worker = W, Source = S, Writer = TestWriter>,
    shape: &Shape,
    owner: &W,
    source: &S,
) where
    W: 'scan,
    S: TableReadServicePort,
{
    assert!(ptr::eq(service.worker(), owner));
    let (bound, _, _) = service.active_io();
    assert!(ptr::eq(bound, source));
    assert_eq!(usize::from(bound.rows()), 3);
    let ctx = UnaryContext {
        shape,
        phase: RunPhase::File(1_u64.into()),
        file_domain: FileDomain::General,
    };
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["key".to_owned().into()],
    });
    let missing = PreparedStep(StepRecipe {
        name: OperatorName::Project,
        data: BoundOperation::Read,
        scope: RecipeScope::Graph,
    });
    let compiled = PreparedStep(StepRecipe {
        name: OperatorName::Project,
        data: BoundOperation::Columns(vec![0.into()].into()),
        scope: RecipeScope::Graph,
    });
    assert_eq!(
        service.execute_eager_unary(&project, &compiled, shape),
        Err(OperatorFault::WrongOperation)
    );
    assert_eq!(
        service.transform(&ctx, &project, &compiled),
        Err(OperatorFault::WrongOperation)
    );
    assert_eq!(service.project_bound(&missing), Err(OperatorFault::Unbound));
    assert_eq!(
        service.execute_unary(&ctx, &project, &missing),
        Err(OperatorFault::Unbound)
    );
    assert_eq!(service.execute_unary(&ctx, &project, &compiled), Ok(()));
}

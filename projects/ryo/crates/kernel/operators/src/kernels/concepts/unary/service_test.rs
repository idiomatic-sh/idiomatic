//! Verify unary relational, aggregation, and text kernels execute on worker buffers.
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;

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
        let mut work = workload(name, 4, Off).expect("unary workload builds");
        let output = execute(&mut work).expect("unary executes");
        assert!(matches!(
            output,
            NodeTable::Materialized(_) | NodeTable::Empty
        ));
    }
}

#[test]
fn execute_unary_preserves_rows_or_fault_across_service_spans() {
    use ryo_symbols::intern::interface::InternServicePort as _;
    for outcome in ["Succeeded", "Failed"] {
        let kit = instrumentation::recording::Recorder::default();
        let mut work = workload(OperatorName::Words, 1, kit.clone()).unwrap();
        if outcome == "Failed" {
            work.context.dictionary = ryo_symbols::factory::new(Off)
                .layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
            let id = work
                .context
                .dictionaries
                .intern(&mut work.context.dictionary, [0xff].as_slice().into());
            assert_eq!(u32::from(id), 0);
            assert!(matches!(
                execute(&mut work),
                Err(OperatorFault::SourceNotText)
            ));
            assert!(matches!(
                crate::run::service::table(&work.worker, work.node),
                NodeTable::Absent
            ));
        } else {
            let NodeTable::Materialized(output) = execute(&mut work).unwrap() else {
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
            "ryo_operators::kernels::service::kernel",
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

use super::interface::UnaryServicePort;
use super::types::{UnaryContext, UnaryScratch};
use crate::kernels::concepts::recipe::types::{BoundOperation, RecipeScope, StepRecipe};
use crate::test_tables::{TestTable, TestWriter};
use crate::{OperatorCall, OperatorFault, ProjectArguments};
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, ShapeColumn},
};
use ryo_table::table_write::interface::TableWriteServicePort as _;

#[test]
fn bound_project_keeps_first_rows_and_refuses_incompatible_modes() {
    use ryo_symbols::intern::interface::InternServicePort as _;
    let shape: Shape = vec![ShapeColumn {
        name: "key".to_owned().into(),
        kind: CellKind::Number,
    }]
    .into();
    let table = TestTable::from_rows(&shape, &[&[7], &[7], &[4]]);
    let dictionaries = ryo_symbols::factory::new(Off);
    let mut file = crate::test_worker::Context {
        dictionary: dictionaries.layer(&ryo_symbols::lookup::types::FrozenDictionary::default()),
        dictionaries: dictionaries.clone(),
        rendered: std::collections::BTreeMap::new(),
        bytes: vec![],
    };
    let kit = instrumentation::recording::Recorder::default();
    let owner = crate::test_worker::kernels(dictionaries, kit.clone());
    let mut writer = TestWriter::new(&shape);
    check(
        &mut super::factory::new(&kit, &owner, &table.reader(), &mut file, &mut writer),
        &shape,
    );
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

fn check<'scan>(service: &mut impl UnaryServicePort<'scan, Writer = TestWriter>, shape: &Shape) {
    use ryo_table::stored_read::interface::StoredReadServicePort as _;
    let source = service.active_io().source;
    assert_eq!(usize::from(source.rows()), 3);
    let ctx = UnaryContext {
        shape,
        phase: crate::RunPhase::File(1_u64.into()),
        file_domain: crate::operands::types::FileDomain::General,
    };
    let mut scratch = UnaryScratch {
        graph: &mut crate::kernels::schema::GraphScratch::default(),
        projected: &mut crate::run::concepts::row_groups::schema::DistinctRows::default(),
        numbers: &mut Vec::new(),
    };
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["key".to_owned().into()],
    });
    let missing = StepRecipe {
        name: OperatorName::Project,
        data: BoundOperation::Read,
        scope: RecipeScope::Graph,
    };
    let compiled = StepRecipe {
        name: OperatorName::Project,
        data: BoundOperation::Columns(vec![0.into()].into()),
        scope: RecipeScope::Graph,
    };
    assert_eq!(
        service.execute_eager_unary(&project, &compiled, shape),
        Err(OperatorFault::WrongOperation)
    );
    assert_eq!(
        service.transform(&ctx, &project, &compiled),
        Err(OperatorFault::WrongOperation)
    );
    assert_eq!(
        service.project_bound(&missing, &mut scratch),
        Err(OperatorFault::Unbound)
    );
    assert_eq!(
        service.execute_unary(&ctx, &mut scratch, &project, &missing),
        Err(OperatorFault::Unbound)
    );
    assert_eq!(
        service.execute_unary(&ctx, &mut scratch, &project, &compiled),
        Ok(())
    );
    assert_eq!(scratch.numbers.as_slice(), &[0.into(), 2.into()]);
}

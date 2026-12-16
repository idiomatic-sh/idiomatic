//! Projection resolves columns from the provided input schema.
use crate::active_kernel::interface::ActiveKernelServicePort as _;
use crate::compare::types::Function;
use crate::kernel_prepare::interface::OperatorShapeServicePort;
use crate::kernels::interface::KernelsServicePort;
use crate::kernels::types::KernelRun;
use crate::kernels::types::SelectionPolicies;
use crate::operator_catalog::concepts::operator_bindings;
use crate::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use crate::operator_catalog::types::{OperatorCall, OperatorName};
use crate::run::concepts::writer_store::interface::{
    WriterSessionServicePort as _, WriterStoreServicePort,
};
use crate::run::interface::RunServicePort as _;
use crate::run::types::TestFrame;
use crate::run::types::{NodeTable, TableHandle, WriterSlot};
use crate::scalar_selection::interface::ScalarSelectionServicePort;
use crate::test_tables::Store;
use crate::test_tables::TestTable;
use crate::{test_streams, test_worker};
use instrumentation::Off;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use std::cell::OnceCell;

#[derive(Clone, Debug, PartialEq, Eq)]
struct TextPredicate(Function);

impl ScalarSelectionServicePort for TextPredicate {
    fn select(&self, function: Function) -> Function {
        if function == Function::StartsWith {
            self.0
        } else {
            function
        }
    }
}

#[test]
fn projection_binds_and_reads_the_named_source_column() {
    let kernel_words = ryo_symbols::factory::new(Off);
    check(&super::super::super::factory::new::<
        Store,
        _,
        _,
        _,
        _,
        _,
        _,
        _,
        _,
        _,
        _,
    >(
        &crate::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off),
        crate::compare::factory::new(
            crate::builder::evaluation(TextPredicate(Function::EndsWith), &Off),
            Off,
        ),
        crate::compare::concepts::binding::factory::new(Off, kernel_words.clone()),
        Off,
        SelectionPolicies {
            planner: crate::operator_catalog::concepts::select_execution::factory::new(Off),
            access: crate::kernels::concepts::selection_access::factory::new(Off),
        },
        crate::kernels::concepts::select_uniqueness::factory::new(Off),
        crate::builder::execution(Off, kernel_words),
    ));
}

fn check(
    service: &(
         impl KernelsServicePort<Store, Selection = TextPredicate>
         + OperatorShapeServicePort<OperatorCall>
     ),
) {
    assert_eq!(
        service.selected_functions(),
        &TextPredicate(Function::EndsWith)
    );
    assert_eq!(
        service.selected_functions().select(Function::StartsWith),
        Function::EndsWith
    );
    assert_eq!(
        service.selected_functions().select(Function::Lower),
        Function::Lower
    );
    let (expected, project, _) = crate::kernels::service_test::unary();
    let input = Shape::from(vec![
        ShapeColumn {
            name: "unused".to_owned().into(),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: "item".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    assert_eq!(service.shape_of(&project, &[&input]), Ok(expected.clone()));
    assert_eq!(
        service.shape_of(&project, &[]),
        Err(OperatorFault::MissingInput)
    );
    let unrelated = Shape::from(vec![ShapeColumn {
        name: "unused".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    assert_eq!(
        service.shape_of(&project, &[&unrelated]),
        Err(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
            name: "item".to_owned().into(),
            shape: unrelated.clone(),
        })))
    );

    project_rows(service, &input, &expected, &project, unrelated);
}

fn project_rows(
    service: &impl KernelsServicePort<Store>,
    input: &Shape,
    expected: &Shape,
    project: &OperatorCall,
    unrelated: Shape,
) {
    let table = TestTable::from_rows(input, &[&[9, 41], &[9, 43], &[8, 41]]);
    let mut work = test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        project,
        [test_streams::relation()],
        std::slice::from_ref(input),
        vec![table],
        Off,
    )
    .unwrap();
    assert_eq!(
        service
            .prepare(
                &work.plan,
                work.node,
                &[&unrelated],
                &[],
                &mut work.context.dictionary
            )
            .map(|step| step.as_ref().name),
        Err(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
            name: "item".to_owned().into(),
            shape: unrelated,
        })))
    );
    assert_eq!(
        service
            .prepare_for_run(
                &work.plan,
                u32::MAX.into(),
                &[],
                &mut work.context.dictionary
            )
            .map(|step| step.as_ref().name),
        Err(OperatorFault::NotRun)
    );
    let explicit = service
        .prepare(
            &work.plan,
            work.node,
            &[input],
            &[],
            &mut work.context.dictionary,
        )
        .unwrap();
    assert_eq!(explicit.as_ref().name, OperatorName::Project);
    let derived = service
        .prepare_for_run(&work.plan, work.node, &[], &mut work.context.dictionary)
        .unwrap();
    assert_eq!(derived.as_ref().name, OperatorName::Project);
    for step in [explicit, derived] {
        let TestFrame { driver, buffers } = work.worker.split_frame();
        let _slot = <Store as WriterStoreServicePort>::Session::from((
            &mut buffers.store,
            &mut buffers.scratch,
        ))
        .ensure_output_slot(WriterSlot::Output(work.node), expected);
        let run = KernelRun {
            program: &work.plan,
            node: work.node,
            excluded: None,
            frame_slots: &[const { OnceCell::new() }; 2],
            rows_in: 0_u64.into(),
            output: NodeTable::Absent,
        };
        let outcome = crate::kernels::service_test::open(
            service,
            driver,
            &mut work.input,
            &mut work.context,
            buffers,
            run,
        )
        .kernel(&step);
        assert_eq!(outcome.answer, Ok(()));
        assert_eq!(outcome.rows_in, 3_u64.into());
        let NodeTable::Materialized(TableHandle::Owned(output)) = outcome.output else {
            panic!("the projection must publish its owned table");
        };
        assert_eq!(output.rows_as_words(), [vec![41], vec![43]]);
    }
}

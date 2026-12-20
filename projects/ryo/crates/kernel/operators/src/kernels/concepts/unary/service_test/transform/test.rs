//! A text transform after an incompatible expression.
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::recipe::types::{BoundOperation, RecipeScope, StepRecipe};
use crate::kernels::concepts::unary::interface::UnaryServicePort;
use crate::kernels::concepts::unary_binding::types::UnaryContext;
use crate::kernels::concepts::unary_binding::types::UnaryScratch;
use crate::kernels::schema::GraphScratch;
use crate::operands::types::FileDomain;
use crate::operator_catalog::{
    errors::OperatorFault,
    types::{OperatorCall, OperatorName, ProjectArguments},
};
use crate::run::concepts::row_groups::schema::DistinctRows;
use crate::run::types::RunPhase;
use crate::test_operations;
use crate::test_tables::TestWriter;
use instrumentation::Off;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowBuffer;
use ryo_table::table_write::interface::TableWriteServicePort as _;
#[test]
fn direct_transform_recovers_after_a_non_transform_call() {
    let mut work = test_operations::workload(OperatorName::Words, 1, Off).expect("word input");
    let node = &work.plan.as_ref()[work.node];
    let owner = crate::kernels::concepts::unary_binding::service_test::worker(
        crate::kernel_fixture::symbols(Off),
        Off,
    );
    let mut writer = TestWriter::new(&node.shape);
    let reader = work.input.tables[0].reader();
    check(
        &mut super::super::super::factory::new(
            &owner,
            &reader,
            &mut work.context,
            &mut writer,
            UnaryScratch {
                graph: &mut GraphScratch::default(),
                projected: &mut DistinctRows::default(),
                numbers: &mut RowBuffer::default(),
            },
        ),
        &node.source_shapes[0],
        &node.call,
    );
    assert_eq!(
        writer.finish().rows_as_words(),
        [
            [0, 0, 1, 0, 0, 0, 7, 0, 0, 0, 1],
            [0, 0, 1, 0, 0, 0, 7, 0, 0, 0, 2],
            [0, 0, 1, 0, 0, 0, 7, 0, 0, 0, 3],
        ]
    );
}

fn check<'scan>(
    service: &mut impl UnaryServicePort<'scan, Writer = TestWriter>,
    shape: &Shape,
    words: &OperatorCall,
) {
    let ctx = UnaryContext {
        shape,
        phase: RunPhase::File(1_u64.into()),
        file_domain: FileDomain::General,
    };
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["key".to_owned().into()],
    });
    let step = PreparedStep(StepRecipe {
        name: OperatorName::Words,
        data: BoundOperation::Read,
        scope: RecipeScope::Graph,
    });
    assert_eq!(
        service.transform(&ctx, &project, &step),
        Err(OperatorFault::WrongOperation)
    );
    assert_eq!(service.transform(&ctx, words, &step), Ok(()));
}

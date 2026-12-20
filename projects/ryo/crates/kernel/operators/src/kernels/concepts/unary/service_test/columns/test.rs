//! A projection followed by an eager extension on one bound sink.
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::recipe::types::{BoundOperation, RecipeScope, StepRecipe};
use crate::kernels::concepts::unary::interface::UnaryServicePort;
use crate::kernels::concepts::unary_binding::types::UnaryScratch;
use crate::kernels::schema::GraphScratch;
use crate::operator_catalog::{
    errors::OperatorFault,
    types::{OperatorCall, OperatorName, ProjectArguments},
};
use crate::run::concepts::row_groups::schema::DistinctRows;
use crate::test_streams;
use crate::test_tables::TestTable;
use crate::test_tables::TestWriter;
use crate::test_worker::Context;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowBuffer;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use std::collections::BTreeMap;

#[test]
fn direct_projection_and_extension_recover_on_the_same_writer() {
    let key = ShapeColumn {
        name: "key".to_owned().into(),
        kind: CellKind::Number,
    };
    let shape: Shape = vec![key.clone()].into();
    let extended: Shape = vec![
        key,
        ShapeColumn {
            name: "answer".to_owned().into(),
            kind: CellKind::Number,
        },
    ]
    .into();
    let table = TestTable::from_rows(&shape, &[&[7], &[8], &[4]]);
    let dictionaries = crate::kernel_fixture::symbols(Off);
    let mut file = Context {
        dictionary: dictionaries.layer(&FrozenDictionary::default()),
        dictionaries: dictionaries.clone(),
        rendered: BTreeMap::new(),
        bytes: vec![],
    };
    let owner = crate::kernels::concepts::unary_binding::service_test::worker(dictionaries, Off);
    let source = table.reader();
    let mut writer = TestWriter::new(&extended);
    check(
        &mut super::super::super::factory::new(
            &owner,
            &source,
            &mut file,
            &mut writer,
            UnaryScratch {
                graph: &mut GraphScratch::default(),
                projected: &mut DistinctRows::default(),
                numbers: &mut RowBuffer::default(),
            },
        ),
        &shape,
    );
    assert_eq!(writer.finish().rows_as_words(), [[7, 42], [8, 42], [4, 42]]);
}

fn check<'scan>(service: &mut impl UnaryServicePort<'scan, Writer = TestWriter>, shape: &Shape) {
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
    assert_eq!(service.project_bound(&missing), Err(OperatorFault::Unbound));
    assert_eq!(service.project_bound(&compiled), Ok(()));
    assert_eq!(
        service.execute_eager_unary(&project, &compiled, shape),
        Err(OperatorFault::WrongOperation)
    );
    let extend = test_streams::extend(vec![("answer", test_streams::number(42))]);
    let step = PreparedStep(StepRecipe {
        name: OperatorName::Extend,
        data: BoundOperation::Read,
        scope: RecipeScope::Graph,
    });
    assert_eq!(service.execute_eager_unary(&extend, &step, shape), Ok(()));
}

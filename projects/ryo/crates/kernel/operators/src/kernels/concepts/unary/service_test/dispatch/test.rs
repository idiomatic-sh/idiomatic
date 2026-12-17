//! A wrong recipe cannot publish rows or interfere with the next file loan.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::recipe::types::{BoundOperation, RecipeScope, StepRecipe};
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use crate::kernels::concepts::unary_binding::types::{UnaryContext, UnaryScratch, UnaryStep};
use crate::kernels::concepts::unary_dispatch::interface::UnaryDispatchServicePort;
use crate::operands::types::FileDomain;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use crate::operator_catalog::types::{
    OperatorCall, OperatorName, ProjectArguments, RenderSyntaxArguments,
};
use crate::run::types::{FileBuffers, RunPhase};
use crate::test_dispatch;
use crate::test_streams;
use crate::test_tables::{Store, TestTable, TestWriter};
use crate::test_worker::Context;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_read::interface::TableReadServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use std::collections::BTreeMap;

#[test]
fn rows_columns_and_render_preserve_written_order_and_refuse_incompatible_calls() {
    let shape = test_dispatch::numeric_shape(1);
    let output = |name: &str, kind| {
        Shape::from(vec![
            shape.as_ref()[0].clone(),
            ShapeColumn {
                name: name.to_owned().into(),
                kind,
            },
        ])
    };
    let wide = output("answer", CellKind::Number);
    let text = output("text", CellKind::Symbol);
    let table = TestTable::from_rows(&shape, &[&[1], &[0], &[1]]);
    let source = table.reader();
    let dictionaries = crate::kernel_fixture::symbols(Off);
    let owner =
        crate::kernels::concepts::unary_binding::service_test::worker(dictionaries.clone(), Off);
    let [
        mut projection,
        mut bad_rows,
        mut extension,
        mut bad_columns,
        mut rendering,
        mut bad_render,
    ] = [&shape, &shape, &wide, &wide, &text, &text].map(TestWriter::new);
    let mut file = Context {
        dictionary: dictionaries.layer(&FrozenDictionary::default()),
        dictionaries: dictionaries.clone(),
        rendered: BTreeMap::from([(
            "expression".to_owned(),
            vec![None, Some("value".to_owned())],
        )]),
        bytes: Vec::new(),
    };
    let mut buffers = FileBuffers::from(Store::<false>::default());
    // Eager dispatch receives a writer already prefixed by the execution worker.
    extension.append(source.batches(), source.rows());
    for (case, writer) in [
        (Trial::Unbound, &mut bad_rows),
        (Trial::Project, &mut projection),
        (Trial::WrongOperation, &mut bad_columns),
        (Trial::Extend, &mut extension),
        (Trial::UnknownColumn, &mut bad_render),
        (Trial::Render, &mut rendering),
    ] {
        check(
            dispatch(
                &owner,
                &source,
                &mut file,
                writer,
                UnaryScratch::from(&mut buffers.scratch),
            ),
            case,
            &shape,
        );
    }
    assert_eq!(projection.finish().rows_as_words(), [[1], [0]]);
    assert_eq!(
        extension.finish().rows_as_words(),
        [[1, 42], [0, 42], [1, 42]]
    );
    assert_eq!(rendering.finish().rows_as_words(), [[1, 0], [1, 0]]);
    for rejected in [bad_rows, bad_columns, bad_render] {
        assert_eq!(rejected.finish().rows_as_words(), Vec::<Vec<u64>>::new());
    }
}

fn dispatch<'a, W, S, F>(
    worker: &'a W,
    source: &'a S,
    file: &'a mut F,
    writer: &'a mut TestWriter,
    scratch: UnaryScratch<'a>,
) -> impl UnaryDispatchServicePort<Writer = TestWriter> + 'a
where
    W: UnaryBindingServicePort,
    S: TableReadServicePort,
    F: FileResourcesServicePort,
{
    W::Dispatch::from((worker, source, file, writer, scratch))
}

#[derive(Clone, Copy)]
enum Trial {
    Unbound,
    Project,
    WrongOperation,
    Extend,
    UnknownColumn,
    Render,
}

fn check(dispatch: impl UnaryDispatchServicePort<Writer = TestWriter>, case: Trial, shape: &Shape) {
    let context = UnaryContext {
        shape,
        phase: RunPhase::File(1.into()),
        file_domain: FileDomain::General,
    };
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["0".to_owned().into()],
    });
    let extend = test_streams::extend(vec![("answer", test_streams::number(42))]);
    let project_step = PreparedStep(StepRecipe {
        name: OperatorName::Project,
        data: BoundOperation::Columns(vec![0.into()].into()),
        scope: RecipeScope::Graph,
    });
    let read = PreparedStep(StepRecipe {
        name: OperatorName::Extend,
        data: BoundOperation::Read,
        scope: RecipeScope::Graph,
    });
    let render = RenderSyntaxArguments {
        from: 0.into(),
        node: "0".to_owned().into(),
        context: "expression".to_owned().into(),
        output: "text".to_owned().into(),
    };
    let invalid = RenderSyntaxArguments {
        node: "missing".to_owned().into(),
        ..render.clone()
    };

    match case {
        Trial::Unbound => assert_eq!(
            dispatch.rows(
                UnaryStep {
                    operation: &project,
                    recipe: &read
                },
                &context
            ),
            Err(OperatorFault::Unbound)
        ),
        Trial::Project => assert_eq!(
            dispatch.rows(
                UnaryStep {
                    operation: &project,
                    recipe: &project_step
                },
                &context
            ),
            Ok(())
        ),
        Trial::WrongOperation => assert_eq!(
            dispatch.columns(
                UnaryStep {
                    operation: &project,
                    recipe: &project_step
                },
                shape
            ),
            Err(OperatorFault::WrongOperation)
        ),
        Trial::Extend => assert_eq!(
            dispatch.columns(
                UnaryStep {
                    operation: &extend,
                    recipe: &read
                },
                shape
            ),
            Ok(())
        ),
        Trial::UnknownColumn => assert_eq!(
            dispatch.render(&invalid, shape),
            Err(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
                name: "missing".to_owned().into(),
                shape: shape.clone()
            })))
        ),
        Trial::Render => assert_eq!(dispatch.render(&render, shape), Ok(())),
    }
}

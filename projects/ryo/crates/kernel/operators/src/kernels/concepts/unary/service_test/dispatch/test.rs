//! A wrong recipe cannot publish rows or interfere with the next file loan.
use crate::kernels::concepts::recipe::types::{BoundOperation, RecipeScope, StepRecipe};
use crate::kernels::concepts::unary_binding::types::{UnaryContext, UnaryScratch, UnaryStep};
use crate::kernels::concepts::unary_dispatch::interface::UnaryDispatchServicePort;
use crate::kernels::types::PreparedStep;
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
use ryo_table::table_write::interface::TableWriteServicePort as _;
use std::collections::BTreeMap;

fn check(
    projecting: impl UnaryDispatchServicePort<Writer = TestWriter>,
    unbound: impl UnaryDispatchServicePort<Writer = TestWriter>,
    extending: impl UnaryDispatchServicePort<Writer = TestWriter>,
    incompatible: impl UnaryDispatchServicePort<Writer = TestWriter>,
    rendering: impl UnaryDispatchServicePort<Writer = TestWriter>,
    missing: impl UnaryDispatchServicePort<Writer = TestWriter>,
) {
    let shape = test_dispatch::numeric_shape(1);
    let context = UnaryContext {
        shape: &shape,
        phase: RunPhase::File(1.into()),
        file_domain: FileDomain::General,
    };
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["0".to_owned().into()],
    });
    let extend = test_streams::extend(vec![("answer", test_streams::number(42))]);
    let projection = PreparedStep(StepRecipe {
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
    assert_eq!(
        projecting.rows(
            UnaryStep {
                operation: &project,
                recipe: &projection
            },
            &context
        ),
        Ok(())
    );
    assert_eq!(
        unbound.rows(
            UnaryStep {
                operation: &project,
                recipe: &read
            },
            &context
        ),
        Err(OperatorFault::Unbound)
    );
    assert_eq!(
        extending.columns(
            UnaryStep {
                operation: &extend,
                recipe: &read
            },
            &shape
        ),
        Ok(())
    );
    assert_eq!(
        incompatible.columns(
            UnaryStep {
                operation: &project,
                recipe: &projection
            },
            &shape
        ),
        Err(OperatorFault::WrongOperation)
    );
    assert_eq!(rendering.render(&render, &shape), Ok(()));
    assert_eq!(
        missing.render(&invalid, &shape),
        Err(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
            name: "missing".to_owned().into(),
            shape
        })))
    );
}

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
    let reader = table.reader();
    let dictionaries = ryo_symbols::factory::new(Off);
    let owner = crate::test_kernels::worker(dictionaries.clone(), Off);
    let [
        mut projection,
        mut bad_rows,
        mut extension,
        mut bad_columns,
        mut rendering,
        mut bad_render,
    ] = [&shape, &shape, &wide, &wide, &text, &text].map(TestWriter::new);
    let [
        mut rows,
        mut unbound,
        mut columns,
        mut incompatible,
        mut syntax,
        mut unknown,
    ] = [(); 6].map(|()| {
        (
            Context {
                dictionary: dictionaries.layer(&FrozenDictionary::default()),
                dictionaries: dictionaries.clone(),
                rendered: BTreeMap::from([(
                    "expression".to_owned(),
                    vec![None, Some("value".to_owned())],
                )]),
                bytes: Vec::new(),
            },
            FileBuffers::from(Store::<false>::default()),
        )
    });
    // Eager dispatch receives a writer already prefixed by the execution worker.
    extension.append(reader.batches(), reader.rows());
    check(
        super::super::super::factory::new(
            &owner,
            &reader,
            &mut rows.0,
            &mut projection,
            UnaryScratch::from(&mut rows.1.scratch),
        ),
        super::super::super::factory::new(
            &owner,
            &reader,
            &mut unbound.0,
            &mut bad_rows,
            UnaryScratch::from(&mut unbound.1.scratch),
        ),
        super::super::super::factory::new(
            &owner,
            &reader,
            &mut columns.0,
            &mut extension,
            UnaryScratch::from(&mut columns.1.scratch),
        ),
        super::super::super::factory::new(
            &owner,
            &reader,
            &mut incompatible.0,
            &mut bad_columns,
            UnaryScratch::from(&mut incompatible.1.scratch),
        ),
        super::super::super::factory::new(
            &owner,
            &reader,
            &mut syntax.0,
            &mut rendering,
            UnaryScratch::from(&mut syntax.1.scratch),
        ),
        super::super::super::factory::new(
            &owner,
            &reader,
            &mut unknown.0,
            &mut bad_render,
            UnaryScratch::from(&mut unknown.1.scratch),
        ),
    );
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

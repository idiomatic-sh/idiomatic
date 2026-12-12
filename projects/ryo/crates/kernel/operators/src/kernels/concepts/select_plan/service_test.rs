//! Tests for `CompiledSelectPlan` caching, invalidation, and `TableCursors` parity.
use super::service::{compile_select_plan, get_or_compile_select_plan};
use crate::compare::types::{Comparator, Scalar};
use crate::kernels::concepts::flat_eval::schema::{FlatVerdict, INLINE_FLAT};
use crate::kernels::concepts::flat_eval::service::{
    bind_checks, bind_projections, bind_tagged_checks, eval_checks, eval_proj, open_table_cursors,
};
use crate::kernels::concepts::recipe::types::{
    BoundOperation, PreparedStep, RecipeScope, StepRecipe,
};
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, SelectArguments, Selection,
};
use crate::operator_catalog::concepts::arguments::types::{
    CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns,
};
use crate::operator_catalog::concepts::name::types::OperatorName;
use crate::prepare::concepts::steps::types::PlanNodeId;
use crate::run::interface::Run as _;
use crate::run::service::{ended, request_ended, rows};
use crate::run::types::NodeRows;
use crate::test_tables::TestTable;
use crate::test_worker::restore_graph;
use crate::{
    ExpressionColumn, OperatorCall, PlanExpression, PlanInput, RowComparison, SourceAlias,
};
use instrumentation::Off;
use ryo_table::{
    CellKind, CellWord, ColumnName, ColumnNumber, Count, RowNumber, Shape, ShapeColumn,
    StoredRead as _,
};
use std::sync::Arc;

/// Wrap `Selection` inside a `PreparedStep`.
fn make_select_step(selection: Selection, input_count: Count) -> Arc<PreparedStep> {
    let plan = compile_select_plan(&selection, input_count);
    Arc::new(PreparedStep::from(StepRecipe {
        name: OperatorName::Select,
        scope: RecipeScope::Graph,
        data: BoundOperation::Select(selection),
        select_plan: plan,
    }))
}

/// Build a two-source `Select` comparing `a.id <comparator> b.id`.
fn id_join_call(comparator: Comparator) -> OperatorCall {
    let pred = PlanExpression::Compare(RowComparison {
        comparator,
        left: Box::new(PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Written("a".to_owned().into()),
            column: "id".to_owned().into(),
        })),
        right: Box::new(PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Written("b".to_owned().into()),
            column: "id".to_owned().into(),
        })),
    });
    OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                alias: SourceAlias::Written("a".to_owned().into()),
                step: 0.into(),
            },
            SelectSource {
                alias: SourceAlias::Written("b".to_owned().into()),
                step: 1.into(),
            },
        ],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(pred.into()),
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    })
}

/// Extract the compiled `StepRecipe` for node 0 from either the prepared plan or worker cache.
fn step_zero<S>(
    plan: &crate::prepare::types::PreparedProgram,
    worker: &crate::run::types::FileBuffers<S>,
) -> Arc<PreparedStep>
where
    S: ryo_table::Tables,
{
    Arc::clone(
        plan.as_ref()
            .nodes
            .first()
            .and_then(|node| node.binding.as_ref())
            .or_else(|| worker.as_ref().steps.first().and_then(Option::as_ref))
            .expect("select recipe present after execution"),
    )
}

/// Two-column `(id, tag)` schema for join tests.
fn id_tag_shape() -> Shape {
    Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("id".to_owned()),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: ColumnName::from("tag".to_owned()),
            kind: CellKind::Symbol,
        },
    ])
}

#[test]
fn select_plan_caches_across_files_invalidates_on_program_swap_and_clears_on_request_ended() {
    let shape = id_tag_shape();
    let join_call = id_join_call(Comparator::Equal);
    let mut work = restore_graph(
        &[(
            &join_call,
            &[PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
        )],
        &[shape.clone(), shape.clone()],
        vec![
            TestTable::from_rows(&shape, &[&[1, 10]]),
            TestTable::from_rows(&shape, &[&[1, 20]]),
        ],
        Off,
    )
    .expect("join graph binds");
    let node_id = PlanNodeId::from(0_u32);
    work.driver
        .run(
            &work.plan,
            node_id,
            &mut work.worker,
            &mut work.input,
            &mut work.context,
        )
        .expect("first file runs");
    assert!(matches!(
        rows(&work.worker, node_id),
        NodeRows::Materialized(reader) if usize::from(reader.rows()) == 1
    ));
    let first_step = step_zero(&work.plan, &work.worker);
    let first_plan = &first_step.as_ref().as_ref().select_plan;
    assert_eq!(first_plan.state, super::schema::SelectPlanState::Ready);
    assert_eq!(
        first_plan
            .pair
            .as_ref()
            .map(|pair| pair.non_file_pairs.len()),
        Some(1)
    );
    ended(&mut work.worker);
    work.driver
        .run(
            &work.plan,
            node_id,
            &mut work.worker,
            &mut work.input,
            &mut work.context,
        )
        .expect("second file runs");
    assert_eq!(
        first_step.as_ref().as_ref().select_plan.state,
        super::schema::SelectPlanState::Ready
    );
    let other_call = id_join_call(Comparator::NotEqual);
    let other = restore_graph(
        &[(
            &other_call,
            &[PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
        )],
        &[shape.clone(), shape],
        vec![],
        Off,
    )
    .expect("other join graph binds");
    ended(&mut work.worker);
    work.driver
        .run(
            &other.plan,
            node_id,
            &mut work.worker,
            &mut work.input,
            &mut work.context,
        )
        .expect("other program runs on same worker");
    assert!(matches!(rows(&work.worker, node_id), NodeRows::Empty));
    let other_step = step_zero(&other.plan, &work.worker);
    let other_plan = &other_step.as_ref().as_ref().select_plan;
    assert_eq!(other_plan.state, super::schema::SelectPlanState::Ready);
    assert_eq!(
        other_plan
            .pair
            .as_ref()
            .map(|pair| pair.non_file_pairs.len()),
        Some(0)
    );
    request_ended(&mut work.worker);
    assert!(work.worker.as_ref().steps.is_empty());
}

/// Build a `width`-column numeric `Selection` matching `(0, 1, ..., width-1)`.
fn wide_selection(width: usize) -> Selection {
    let mut condition = Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Number)),
        Box::new(Scalar::Value(CellKind::Number, CellWord::from(0_u64))),
    );
    for col in 1..width {
        let col_u32 = u32::try_from(col).unwrap_or(0);
        condition = Scalar::And(
            Box::new(condition),
            Box::new(Scalar::Compare(
                Comparator::Equal,
                Box::new(Scalar::Column(0.into(), col_u32.into(), CellKind::Number)),
                Box::new(Scalar::Value(
                    CellKind::Number,
                    CellWord::from(u64::try_from(col).unwrap_or(0)),
                )),
            )),
        );
    }
    let values = (0..width)
        .map(|col| {
            Scalar::Column(
                0.into(),
                u32::try_from(col).unwrap_or(0).into(),
                CellKind::Number,
            )
        })
        .collect::<Vec<_>>();
    Selection {
        admission: None,
        candidates: Candidates::All,
        multiplicity: Multiplicity::Distinct,
        condition,
        values,
    }
}

#[test]
fn table_cursors_and_bound_specs_cover_inline_and_wide_tables() {
    let width = INLINE_FLAT + 3;
    let shape = Shape::from(
        (0..width)
            .map(|idx| ShapeColumn {
                name: ColumnName::from(format!("c{idx}")),
                kind: CellKind::Number,
            })
            .collect::<Vec<_>>(),
    );
    let row0: Vec<u64> = (0..width)
        .map(|col| u64::try_from(col).unwrap_or(0))
        .collect();
    let row1: Vec<u64> = (0..width)
        .map(|col| u64::try_from(col + 100).unwrap_or(0))
        .collect();
    let table = TestTable::from_rows(&shape, &[row0.as_slice(), row1.as_slice()]);
    let step = make_select_step(wide_selection(width), Count::from(1_usize));
    let plan = get_or_compile_select_plan(step.as_ref().as_ref(), Count::from(1_usize))
        .expect("compiles wide single-source plan");
    let reader = table.reader();
    let cursors = open_table_cursors(&reader).expect("opens wide cursors");
    assert_eq!(cursors.as_slice().len(), width);
    let cols = [cursors.as_slice()];
    let BoundOperation::Select(sel_ref) = &step.as_ref().as_ref().data else {
        panic!("expected select");
    };
    let single = plan.single_checks.as_slice().expect("single checks");
    let bound_checks = bind_tagged_checks(single, None, None, &sel_ref.condition, &cols);
    let mut no_eval = |_: &Scalar, _: &[RowNumber]| -> Result<_, crate::OperatorFault> {
        panic!("all checks must be compiled without fallback")
    };
    assert_eq!(
        eval_checks(bound_checks.as_slice(), &[RowNumber::from(0)], &mut no_eval).unwrap(),
        FlatVerdict::Holds
    );
    assert_eq!(
        eval_checks(bound_checks.as_slice(), &[RowNumber::from(1)], &mut no_eval).unwrap(),
        FlatVerdict::Fails
    );
    let bound_projs = bind_projections(plan.proj_specs.as_slice(), &sel_ref.values, &cols);
    assert_eq!(bound_projs.as_slice().len(), width);
    for (idx, proj) in bound_projs.as_slice().iter().enumerate() {
        let cell = eval_proj(proj, &[RowNumber::from(1)], &mut no_eval).unwrap();
        assert_eq!(u64::from(cell), u64::try_from(idx + 100).unwrap_or(0));
    }
    let empty_entries = bind_checks(&[], &sel_ref.condition, &cols);
    assert_eq!(empty_entries.state(), ryo_tree::Presence::Absent);
    assert_eq!(plan.dedup_clean.as_ref().len(), width);
    assert_eq!(
        plan.dedup_general.as_ref().first().copied(),
        Some(ColumnNumber::from(0_u32))
    );
}

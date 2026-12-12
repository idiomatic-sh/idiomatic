//! Verify join and paired-operator evaluation ordering defers unfilled relations behind selective inputs.
use super::service::{
    choose_pair_partner, choose_paired_first, kept_ordinal, order_pair_readers, partner_ordinal,
};
use crate::compare::types::Scalar;
use crate::operator_catalog::collections::operators::select::types::SelectArguments;
use crate::operator_catalog::concepts::arguments::types::{
    CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns,
};
use crate::test_tables::TestTable;
use crate::test_worker::restore_graph;
use crate::{
    Comparator, ExpressionColumn, OperatorCall, PlanConstant, PlanExpression, PlanInput,
    RowComparison, SourceAlias, TreeForm, TreeInput,
};
use instrumentation::Off;
use ryo_table::{CellKind, Shape, ShapeColumn};

fn eq_col_text(column: &str, text: &str) -> PlanExpression {
    PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left: Box::new(PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Unwritten,
            column: column.to_owned().into(),
        })),
        right: Box::new(PlanExpression::Literal(PlanConstant::Text(
            text.to_owned().into(),
        ))),
    })
}

fn eq_join_node() -> PlanExpression {
    PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left: Box::new(PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Written("a".to_owned().into()),
            column: "id".to_owned().into(),
        })),
        right: Box::new(PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Written("b".to_owned().into()),
            column: "id".to_owned().into(),
        })),
    })
}

#[test]
fn partner_kept_and_reader_order_preserve_schema_positions() {
    assert_eq!(usize::from(partner_ordinal(&ProbeMark::Unmarked)), 1);
    assert_eq!(
        usize::from(partner_ordinal(&ProbeMark::Probed(0.into()))),
        0
    );
    assert_eq!(
        usize::from(partner_ordinal(&ProbeMark::Probed(1.into()))),
        1
    );
    assert_eq!(
        usize::from(partner_ordinal(&ProbeMark::Probed(2.into()))),
        1
    );
    assert_eq!(usize::from(kept_ordinal(0.into())), 1);
    assert_eq!(usize::from(kept_ordinal(1.into())), 0);
    assert_eq!(
        order_pair_readers(0.into(), "kept", "matched"),
        ["matched", "kept"]
    );
    assert_eq!(
        order_pair_readers(1.into(), "kept", "matched"),
        ["kept", "matched"]
    );
}

#[test]
fn unfilled_relation_yields_to_selective_partner_until_filled() {
    let semantic_shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let tree_shape = Shape::from(vec![
        ShapeColumn {
            name: "id".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "kind".to_owned().into(),
            kind: CellKind::Symbol,
        },
    ]);
    let semantic_base = OperatorCall::Base(0.into());
    let syntax_filter = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            alias: SourceAlias::Unwritten,
            step: 0.into(),
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(eq_col_text("kind", "rare_node").into()),
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    });
    let join_call = OperatorCall::Select(SelectArguments {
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
        condition: RowCondition::Tested(eq_join_node().into()),
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    });
    let tree_cols = [0.into(), 1.into()];
    let mut work = restore_graph(
        &[
            (&semantic_base, &[PlanInput::Relation(0.into())]),
            (
                &syntax_filter,
                &[PlanInput::Tree(TreeInput {
                    catalog: ryo_relations::Relation::SyntaxTree,
                    form: TreeForm::Elements,
                    relation: 1.into(),
                    slot: 1.into(),
                    columns: &tree_cols,
                })],
            ),
            (
                &join_call,
                &[PlanInput::Node(0.into()), PlanInput::Node(1.into())],
            ),
        ],
        &[semantic_shape.clone(), tree_shape],
        vec![TestTable::from_rows(&semantic_shape, &[])],
        Off,
    )
    .expect("join graph binds");

    let join_bound = crate::prepare::service::bound_node(&work.plan, 2.into());
    let always_true = Scalar::Value(CellKind::Flag, 1.into());
    assert_eq!(
        usize::from(choose_pair_partner(
            &work.plan,
            join_bound,
            &work.worker,
            &always_true,
            &ProbeMark::Unmarked,
        )),
        0,
        "unfilled semantic relation on source 0 should become partner so selective syntax runs first"
    );
    assert_eq!(
        usize::from(choose_paired_first(&work.plan, join_bound, &work.worker)),
        1,
        "paired operator should evaluate selective source 1 before unfilled semantic source 0"
    );

    assert!(work.worker.as_mut().fills.insert(0.into()));
    assert_eq!(
        usize::from(choose_pair_partner(
            &work.plan,
            join_bound,
            &work.worker,
            &always_true,
            &ProbeMark::Unmarked,
        )),
        1,
        "already-filled relation keeps the default partner ordinal"
    );
    assert_eq!(
        usize::from(choose_paired_first(&work.plan, join_bound, &work.worker)),
        0,
        "already-filled relation keeps the default paired-first ordinal"
    );
}

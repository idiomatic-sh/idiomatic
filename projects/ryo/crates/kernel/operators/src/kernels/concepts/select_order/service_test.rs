//! Verify join and paired-operator evaluation ordering defers unfilled relations behind selective inputs.
use super::interface::SelectOrderServicePort;
use crate::compare::types::Scalar;
use crate::operands::types::{CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns};
use crate::operator_catalog::types::SelectArguments;
use crate::prepare::types::FaultRisk;
use crate::prepare::types_test as prepared;
use crate::run::interface::RunServicePort;
use crate::test_tables::Store;
use crate::test_tables::TestTable;
use crate::test_worker::Work;
use crate::{
    compare::types::Comparator, compare::types::ExpressionColumn, compare::types::PlanConstant,
    compare::types::PlanExpression, compare::types::RowComparison, compare::types::SourceAlias,
    operator_catalog::types::OperatorCall, prepare::types::PlanInput, prepare::types::TreeForm,
    prepare::types::TreeInput, test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::ops::Index;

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
    check(&super::factory::new(Off));
}

fn check(order: &impl SelectOrderServicePort) {
    assert_eq!(order.partner_ordinal(&ProbeMark::Unmarked), 1.into());
    assert_eq!(
        order.partner_ordinal(&ProbeMark::Probed(0.into())),
        0.into()
    );
    assert_eq!(
        order.partner_ordinal(&ProbeMark::Probed(1.into())),
        1.into()
    );
    assert_eq!(
        order.partner_ordinal(&ProbeMark::Probed(2.into())),
        1.into()
    );
    assert_eq!(order.kept_ordinal(0.into()), 1.into());
    assert_eq!(order.kept_ordinal(1.into()), 0.into());
    assert_eq!(
        order.order_pair_readers(0.into(), "kept", "matched"),
        ["matched", "kept"]
    );
    assert_eq!(
        order.order_pair_readers(1.into(), "kept", "matched"),
        ["kept", "matched"]
    );
    let work = unfilled_join();
    let node = Index::index(work.plan.as_ref(), 2.into());
    let condition = Scalar::Value(CellKind::Flag, 1.into());
    assert_eq!(
        order.choose_pair_partner(
            &work.plan,
            node,
            &work.worker.frame().scratch.fills,
            (&condition).into(),
            &ProbeMark::Unmarked
        ),
        0.into()
    );
    assert_eq!(
        order.choose_paired_first(&work.plan, node, &work.worker.frame().scratch.fills),
        1.into()
    );
}

fn unfilled_join()
-> Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>> {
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
    test_worker::restore_graph(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (&semantic_base, &[PlanInput::Relation(0.into())]),
            (
                &syntax_filter,
                &[PlanInput::Tree(TreeInput {
                    catalog: Relation::SyntaxTree,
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
    .expect("join graph binds")
}

#[test]
fn unfilled_relation_yields_to_selective_partner_until_filled() {
    let mut work = unfilled_join();

    let join_bound = Index::index(work.plan.as_ref(), 2.into());
    let kit = Recorder::default();
    let order = super::factory::new(kit.clone());
    let always_true = Scalar::Value(CellKind::Flag, 1.into());
    assert_eq!(
        usize::from(order.choose_pair_partner(
            &work.plan,
            join_bound,
            &work.worker.frame().scratch.fills,
            (&always_true).into(),
            &ProbeMark::Unmarked,
        )),
        0,
        "unfilled semantic relation on source 0 should become partner so selective syntax runs first"
    );
    assert_eq!(
        usize::from(order.choose_paired_first(
            &work.plan,
            join_bound,
            &work.worker.frame().scratch.fills
        )),
        1,
        "paired operator should evaluate selective source 1 before unfilled semantic source 0"
    );

    assert!(work.worker.frame_mut().scratch.fills.0.insert(0.into()));
    assert_eq!(
        usize::from(order.choose_pair_partner(
            &work.plan,
            join_bound,
            &work.worker.frame().scratch.fills,
            (&always_true).into(),
            &ProbeMark::Unmarked,
        )),
        1,
        "already-filled relation keeps the default partner ordinal"
    );
    assert_eq!(
        usize::from(order.choose_paired_first(
            &work.plan,
            join_bound,
            &work.worker.frame().scratch.fills
        )),
        0,
        "already-filled relation keeps the default paired-first ordinal"
    );
    let snapshot = kit.snapshot().expect("both selection spans closed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::select_order::service::choose_paired_first"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.outcomes["Left"], 1);
    assert_eq!(point.outcomes["Right"], 1);
}

#[test]
fn choose_paired_first_preserves_fault_order_on_either_side() {
    for side in [0, 1] {
        let mut work = unfilled_join();
        prepared::edit_graph(&mut work.plan).nodes[side]
            .profile
            .subgraph_may_fault = FaultRisk::MayFault;
        let node = Index::index(work.plan.as_ref(), 2.into());
        let kit = Recorder::default();
        let first = super::factory::new(kit.clone()).choose_paired_first(
            &work.plan,
            node,
            &work.worker.frame().scratch.fills,
        );
        assert_eq!(usize::from(first), 0);
        let snapshot = kit.snapshot().expect("fault-sensitive choice closed");
        let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::select_order::service::choose_paired_first"];
        assert_eq!(point.calls, 1);
        assert_eq!(point.outcomes["Left"], 1);
    }
}

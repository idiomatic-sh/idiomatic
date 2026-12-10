//! Verify select kernel execution and seeded target recognition on worker buffers.
use super::service::seeded_target;
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;

#[test]
fn runs_select_kernel_end_to_end() {
    let mut work = workload(OperatorName::Select, 4, Off).expect("select workload builds");
    let bound = crate::prepare::service::bound_node(&work.plan, work.node);
    if let (crate::OperatorCall::Select(args), Some(step)) = (&bound.call, &bound.binding)
        && let crate::kernels::concepts::recipe::types::BoundOperation::Select(selection) =
            &step.as_ref().as_ref().data
    {
        assert!(seeded_target(&work.plan, &work.worker, bound, selection, args).is_none());
    }
    let output = execute(&mut work).expect("select executes");
    assert!(matches!(output, NodeTable::Materialized(_)));
}

#[test]
fn single_source_projection_skips_distinct_when_retaining_elements_id() {
    use crate::operator_catalog::collections::operators::select::types::{
        Multiplicity, SelectArguments,
    };
    use crate::operator_catalog::concepts::arguments::types::{
        CountMark, ProbeMark, RowCondition, SelectItem, SelectSource, SelectedColumns,
    };
    use crate::{
        ExpressionColumn, OperatorCall, PlanExpression, PlanInput, SourceAlias, TreeForm, TreeInput,
    };
    use ryo_table::{CellKind, Shape, ShapeColumn};

    let elem_shape = Shape::from(vec![
        ShapeColumn {
            name: "id".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "kind".to_owned().into(),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: "text".to_owned().into(),
            kind: CellKind::Symbol,
        },
    ]);
    let select_cols = |cols: &[&str]| {
        OperatorCall::Select(SelectArguments {
            sources: vec![SelectSource {
                step: 0.into(),
                alias: SourceAlias::Unwritten,
            }],
            columns: SelectedColumns::Items(
                cols.iter()
                    .map(|name| SelectItem {
                        name: (*name).to_owned().into(),
                        value: PlanExpression::Column(ExpressionColumn {
                            alias: SourceAlias::Unwritten,
                            column: (*name).to_owned().into(),
                        }),
                    })
                    .collect::<Vec<_>>()
                    .into(),
            ),
            condition: RowCondition::Every,
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        })
    };
    let base_call = OperatorCall::Base(0.into());
    let keep_id = select_cols(&["id", "kind"]);
    let chain_id = select_cols(&["id"]);
    let drop_id = select_cols(&["kind"]);
    let tree_cols = [0.into(), 1.into(), 2.into()];
    let work = crate::test_worker::restore_graph(
        &[
            (
                &base_call,
                &[PlanInput::Tree(TreeInput {
                    catalog: ryo_relations::Relation::SyntaxTree,
                    form: TreeForm::Elements,
                    relation: 0.into(),
                    slot: 0.into(),
                    columns: &tree_cols,
                })],
            ),
            (&keep_id, &[PlanInput::Node(0.into())]),
            (&chain_id, &[PlanInput::Node(1.into())]),
            (&drop_id, &[PlanInput::Node(0.into())]),
        ],
        &[elem_shape],
        Vec::new(),
        Off,
    )
    .expect("graph binds");

    let multiplicity_of = |id: u32| {
        let bound = crate::prepare::service::bound_node(&work.plan, id.into());
        let step = bound.binding.as_ref().expect("bound select");
        let crate::kernels::concepts::recipe::types::BoundOperation::Select(sel) =
            &step.as_ref().as_ref().data
        else {
            panic!("expected select binding");
        };
        sel.multiplicity
    };
    assert_eq!(multiplicity_of(1), Multiplicity::All);
    assert_eq!(multiplicity_of(2), Multiplicity::All);
    assert_eq!(multiplicity_of(3), Multiplicity::Distinct);
}

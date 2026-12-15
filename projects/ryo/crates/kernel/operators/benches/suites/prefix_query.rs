//! The structural edge query and its typed numeric marker.
use super::operator_catalog;
use crate::fixtures;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::{
    compare::types::{Comparator, PlanConstant, PlanNumber, SourceAlias},
    operands::types::{
        CountMark, Direction, ExistsMark, ExtendedValue, ProbeMark, RowCondition, SelectSource,
        SelectedColumns,
    },
    operator_catalog::types::{
        AntijoinArguments, AxisArguments, ExtendArguments, OperatorCall, SelectArguments,
        UnionArguments,
    },
};

/// The captured edge is retained only if its child has a block parent.
fn require_parent() -> OperatorCall {
    let edge = SourceAlias::Written("e".to_owned().into());
    let axis = SourceAlias::Written("a".to_owned().into());
    let condition = fixtures::cmp_expr(
        Comparator::Equal,
        fixtures::col_expr(edge.clone(), "id"),
        fixtures::col_expr(axis.clone(), "id"),
    );
    OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: 0.into(),
                alias: edge.clone(),
            },
            SelectSource {
                step: 1.into(),
                alias: axis,
            },
        ],
        columns: SelectedColumns::Items(
            vec![
                fixtures::select_item(edge.clone(), "id", "id"),
                fixtures::select_item(edge, "field", "field"),
            ]
            .into(),
        ),
        condition: RowCondition::Tested(condition.into()),
        count: CountMark::Unmarked,
        probe: ProbeMark::Probed(1.into()),
    })
}

/// Fixed output used to check that the unary stage retains numeric literals.
pub(super) fn marker() -> ExtendArguments {
    ExtendArguments {
        from: 0.into(),
        values: vec![ExtendedValue {
            name: "marker".to_owned().into(),
            value: PlanConstant::Number(PlanNumber::Whole(7_i64.into())),
        }],
    }
}

/// The edge capture starts with elements, edges, identifiers and the filtered join.
/// Block and wrapper IDs cannot remove the surviving identifier.
pub(super) fn extend_edge(steps: &mut Vec<(OperatorCall, Vec<PlanInput<'_>>)>) {
    let node = |i: u32| PlanInput::Node(i.into());
    let anti = || {
        OperatorCall::Antijoin(AntijoinArguments {
            left: 0.into(),
            right: 1.into(),
            left_on: vec!["id".to_owned().into()],
            right_on: vec!["id".to_owned().into()],
        })
    };
    for kind in ["block", "wrapper"] {
        steps.push((operator_catalog::prefix_call(kind, None), vec![node(0)]));
    }
    steps.push((
        OperatorCall::Axis(AxisArguments {
            from: 0.into(),
            relation: 1.into(),
            domain: 2.into(),
            direction: Direction::Parent,
            exists: ExistsMark::Unmarked,
        }),
        vec![node(2), node(1), node(4)],
    ));
    steps.push((
        OperatorCall::Select(SelectArguments {
            sources: vec![SelectSource {
                step: 0.into(),
                alias: SourceAlias::Unwritten,
            }],
            columns: SelectedColumns::All,
            condition: RowCondition::Every,
            count: CountMark::Unmarked,
            probe: ProbeMark::Unmarked,
        }),
        vec![node(3)],
    ));
    steps.push((OperatorCall::Extend(marker()), vec![node(7)]));
    steps.push((
        OperatorCall::Union(UnionArguments {
            left: 0.into(),
            right: 1.into(),
            extra: Vec::new(),
        }),
        vec![node(4), node(5)],
    ));
    steps.push((anti(), vec![node(8), node(4)]));
    steps.push((anti(), vec![node(10), node(9)]));
    steps.push((require_parent(), vec![node(11), node(6)]));
}

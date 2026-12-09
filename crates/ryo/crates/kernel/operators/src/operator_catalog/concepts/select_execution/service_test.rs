//! Verify select shape derivation, candidate scanning, and seed projection matching.
use super::service::{next_candidate, open_candidates, projected, seed_projection};
use crate::compare::service::CompareService;
use crate::compare::types::{
    Comparator, ExpressionColumn, PlanExpression, RowComparison, SourceAlias,
};
use crate::kernels::concepts::binding::interface::KernelPrepare as _;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::service::KernelsService;
use crate::operator_catalog::collections::operators::select::types::{Candidates, SelectArguments};
use crate::operator_catalog::types::{
    CountMark, OperatorCall, ProbeMark, RowCondition, SelectSource, SelectedColumns,
};
use crate::prepare::types::{PlanInput, PlanNodeId};
use crate::test_tables::TestTable;
use crate::test_worker;
use instrumentation::Off;
use ryo_symbols::{FrozenDictionary, intern::service::layer};
use ryo_table::{CellKind, RowHit, Shape, ShapeColumn};

#[test]
fn derives_projected_shape_scans_candidates_and_recognizes_seed_join() {
    let left_shape = Shape::from(vec![ShapeColumn {
        name: String::from("a").into(),
        kind: CellKind::Node,
    }]);
    let right_shape = Shape::from(vec![
        ShapeColumn {
            name: String::from("from").into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: String::from("to").into(),
            kind: CellKind::Node,
        },
    ]);
    let args = SelectArguments {
        sources: vec![
            SelectSource {
                step: 0.into(),
                alias: SourceAlias::Unwritten,
            },
            SelectSource {
                step: 1.into(),
                alias: SourceAlias::Unwritten,
            },
        ],
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(PlanExpression::Column(ExpressionColumn {
                    alias: SourceAlias::Unwritten,
                    column: String::from("a").into(),
                })),
                right: Box::new(PlanExpression::Column(ExpressionColumn {
                    alias: SourceAlias::Unwritten,
                    column: String::from("from").into(),
                })),
            })
            .into(),
        ),
        columns: SelectedColumns::All,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };
    let shape = projected(&args, &[&left_shape, &right_shape]).expect("projected shape");
    assert_eq!(ryo_table::table::service::columns(&shape).len(), 3);

    let mut symbols = layer(&FrozenDictionary::default());
    let kernels = KernelsService::new(CompareService::new(Off), Off);
    let call = OperatorCall::Select(args.clone());
    let left = TestTable::from_rows(&left_shape, &[&[1], &[2]]);
    let right = TestTable::from_rows(&right_shape, &[&[2, 9]]);
    let work = test_worker::restore(
        &call,
        [PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
        &[left_shape.clone(), right_shape.clone()],
        vec![left.clone(), right.clone()],
        Off,
    )
    .expect("select program prepares");
    let step = kernels
        .prepare(
            &work.plan,
            PlanNodeId::from(0),
            &[&left_shape, &right_shape],
            &[],
            &mut symbols,
        )
        .expect("selection prepares");
    let BoundOperation::Select(selection) = &step.as_ref().data else {
        panic!("expected select binding");
    };
    assert!(seed_projection(selection, &args).is_some());

    let inputs = [left.reader(), right.reader()];
    let mut scan = open_candidates(
        Candidates::Pair {
            left: 0.into(),
            right: 0.into(),
        },
        &ProbeMark::Unmarked,
        &inputs,
    )
    .expect("open scan");
    let mut visited = Vec::new();
    let mut hit = RowHit::Miss;
    while let Some(rows) = next_candidate(&mut scan, hit).expect("candidate scan") {
        visited.push(rows.to_vec());
        hit = RowHit::Hit;
    }
    assert_eq!(visited, vec![vec![1.into(), 0.into()]]);
}

//! Verify select shape derivation, candidate scanning, and seed projection matching.
use super::service::{projected, seed_projection, visit};
use crate::compare::service::CompareService;
use crate::compare::types::{
    Comparator, ExpressionColumn, PlanExpression, RowComparison, SourceAlias,
};
use crate::operator_catalog::collections::operators::select::item::prepare;
use crate::operator_catalog::collections::operators::select::types::{Candidates, SelectArguments};
use crate::operator_catalog::types::{
    CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns,
};
use crate::test_tables::TestTable;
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
    let selection = prepare(
        &args,
        &[&left_shape, &right_shape],
        &CompareService::new(Off),
        &mut symbols,
    )
    .expect("selection prepares");
    assert!(seed_projection(&selection, &args).is_some());

    let left = TestTable::from_rows(&left_shape, &[&[1], &[2]]);
    let right = TestTable::from_rows(&right_shape, &[&[2, 9]]);
    let mut visited = Vec::new();
    visit(
        Candidates::Pair {
            left: 0.into(),
            right: 0.into(),
        },
        &ProbeMark::Unmarked,
        &[left.reader(), right.reader()],
        |rows| {
            visited.push(rows.to_vec());
            Ok(RowHit::Hit)
        },
    )
    .expect("candidate scan");
    assert_eq!(visited, vec![vec![1.into(), 0.into()]]);
}

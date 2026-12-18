//! Complete structural class identities observed through the file worker.
use crate::cases::Recipe;
use crate::test_dispatch;
use crate::test_tables::TestTable;
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName, operator_catalog::types::ProjectArguments,
    operator_catalog::types::SubtreeClassArguments, prepare::types::PlanInput,
    run::types::NodeTable, test_worker,
};
use instrumentation::Off;
use rustc_hash::FxHasher;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, ShapeColumn};
use std::hash::Hasher as _;

/// Named columns supplied by the four physical relations.
fn shape(fields: &[&str]) -> Shape {
    Shape::from(
        fields
            .iter()
            .map(|name| ShapeColumn {
                name: (*name).to_owned().into(),
                kind: CellKind::Number,
            })
            .collect::<Vec<_>>(),
    )
}

#[test]
fn subtree_class_case_table() {
    let (shapes, rows) = subtree_fixture();
    let call = OperatorCall::SubtreeClass(SubtreeClassArguments {
        from: 0.into(),
        relation: 1.into(),
        labels: 2.into(),
        leaves: 3.into(),
        id: "id".to_owned().into(),
        parent: "parent".to_owned().into(),
        child: "child".to_owned().into(),
        label: vec!["label".to_owned().into()],
        leaf_label: vec!["token".to_owned().into()],
        step: vec!["step".to_owned().into()],
        output: "class".to_owned().into(),
    });
    let mut job = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &call,
        (0_usize..4).map(|i| PlanInput::Supplied(i.into())),
        &shapes,
        rows.into(),
        Off,
    )
    .unwrap();
    let NodeTable::Materialized(table) = test_worker::execute(&mut job).unwrap() else {
        panic!("complete roots have structural classes")
    };
    // First-occurrence labels, reordered edges, duplicate edges and duplicate emitted roots
    // retain their meaning. Missing descendants and unlabeled or cyclic roots have no class.
    assert_eq!(
        table.rows_as_words(),
        [
            [10, 1],
            [20, 1],
            [30, 3],
            [40, 4],
            [60, 0],
            [10, 1],
            [90, 4],
            [91, 5]
        ]
    );
}

/// The selected endpoint controls both discovery and the child class in each signature.
#[test]
fn changing_only_the_child_projection_changes_equivalence() -> Result<(), OperatorFault> {
    let name = |n: usize| ColumnName::from(n.to_string());
    let classify = |child| {
        test_dispatch::hosted_rowset(
            &OperatorCall::SubtreeClass(SubtreeClassArguments {
                from: 0.into(),
                relation: 1.into(),
                labels: 2.into(),
                leaves: 3.into(),
                id: name(0),
                parent: name(0),
                child: name(child),
                step: vec![name(2)],
                label: vec![name(1)],
                leaf_label: vec![name(1)],
                output: "class".to_owned().into(),
            }),
            &[
                (1, &[&[10], &[20]]),
                (4, &[&[10, 11, 7, 11], &[20, 21, 7, 11]]),
                (2, &[&[10, 5], &[20, 5]]),
                (2, &[&[11, 8], &[21, 9]]),
            ],
        )
    };
    // Distinct leaves take classes 0 and 2 immediately before their respective roots.
    assert_eq!(classify(1)?, [[10, 1], [20, 3]]);
    // Both alternate endpoints lead to leaf 11. The parents now share one class.
    assert_eq!(classify(3)?, [[10, 1], [20, 1]]);
    // Neither root can be classified when its endpoint is the absent node 7.
    assert_eq!(classify(2)?, Vec::<Vec<u64>>::new());
    Ok(())
}

/// These two genuinely unequal two-word keys produce the same full `FxHash` even after a family tag.
#[test]
fn same_full_hash_keeps_distinct_rows_and_subtree_classes() -> Result<(), OperatorFault> {
    let cancel = if usize::BITS == 64 {
        0xf135_7aea_2e62_a9c5_u64.wrapping_neg()
    } else {
        let multiplier = 0x93d7_65dd_u32;
        u64::from(multiplier.wrapping_mul(multiplier).wrapping_neg())
    };
    let hash = |family: Option<u64>, pair: [u64; 2]| {
        let mut state = FxHasher::default();
        for word in family.into_iter().chain(pair) {
            state.write_u64(word);
        }
        state.finish()
    };
    for family in [None, Some(1)] {
        assert_eq!(hash(family, [0, 0]), hash(family, [1, cancel]));
    }
    let name = |n: usize| ColumnName::from(n.to_string());
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec![name(0), name(1)],
    });
    assert_eq!(
        test_dispatch::hosted_rowset(
            &project,
            &[(2, &[&[0, 0], &[1, cancel], &[0, 0], &[1, cancel]])]
        )?,
        [[0, 0], [1, cancel]]
    );
    let class = OperatorCall::SubtreeClass(SubtreeClassArguments {
        from: 0.into(),
        relation: 1.into(),
        labels: 2.into(),
        leaves: 3.into(),
        id: name(0),
        parent: name(0),
        child: name(1),
        step: vec![],
        label: vec![],
        leaf_label: vec![name(1), name(2)],
        output: "class".to_owned().into(),
    });
    assert_eq!(
        test_dispatch::hosted_rowset(
            &class,
            &[
                (1, &[&[10], &[20], &[30]]),
                (2, &[]),
                (1, &[]),
                (3, &[&[10, 0, 0], &[20, 1, cancel], &[30, 0, 0]]),
            ]
        )?,
        [[10, 0], [20, 1], [30, 0]]
    );
    Ok(())
}

/// Roots, links, labels and leaves from the historical structural classification case.
fn subtree_fixture() -> ([Shape; 4], [TestTable; 4]) {
    let shapes = [
        shape(&["id"]),
        shape(&["parent", "child", "step"]),
        shape(&["id", "label"]),
        shape(&["id", "token"]),
    ];
    let rows = [
        TestTable::from_rows(
            &shapes[0],
            &[
                &[10],
                &[20],
                &[30],
                &[40],
                &[50],
                &[60],
                &[10],
                &[70],
                &[80],
                &[90],
                &[91],
            ],
        ),
        TestTable::from_rows(
            &shapes[1],
            &[
                &[10, 11, 2],
                &[20, 21, 2],
                &[30, 31, 2],
                &[40, 41, 2],
                &[40, 42, 3],
                &[50, 51, 2],
                &[60, 51, 1],
                &[70, 70, 1],
                &[90, 42, 3],
                &[90, 41, 2],
                &[91, 41, 2],
                &[91, 41, 2],
                &[999, 998, 9],
            ],
        ),
        TestTable::from_rows(
            &shapes[2],
            &[
                &[10, 7],
                &[10, 777],
                &[20, 7],
                &[30, 7],
                &[40, 7],
                &[50, 7],
                &[60, 7],
                &[70, 7],
                &[90, 7],
                &[91, 7],
                &[999, 999],
            ],
        ),
        TestTable::from_rows(
            &shapes[3],
            &[
                &[11, 8],
                &[21, 8],
                &[31, 9],
                &[41, 8],
                &[42, 8],
                &[60, 8],
                &[60, 888],
            ],
        ),
    ];
    (shapes, rows)
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        operator_sample!(SubtreeClass, super::factory::new),
        OperatorName::SubtreeClass,
        &[0, 1, 2, 3],
        crate::cases::appended(&[("output", CellKind::Number)]),
        Recipe::Read,
    );
}

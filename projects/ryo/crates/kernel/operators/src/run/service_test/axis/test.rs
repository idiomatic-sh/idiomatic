//! The public worker walks materialized edges in their stored order.
#![cfg(test)]
use crate::test_tables::TestTable;
use crate::{
    operands::types::Direction, operands::types::ExistsMark,
    operator_catalog::types::AxisArguments, operator_catalog::types::OperatorCall,
    prepare::types::PlanInput, run::types::NodeTable, test_worker,
};
use instrumentation::Off;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

const OTHER_FILE: u64 = 1_u64 << 32;

const COMPUTED: &str =
    "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/axis/test.rs";
const ORIGINAL: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/axis/test.rs";
/// Run materialized starts, edges and allowed rows through the public worker.
fn computed_axis(
    direction: Direction,
    starts: &[&[u64]],
    edges: &[[u64; 2]],
    allowed: &[&[u64]],
) -> Vec<Vec<u64>> {
    let shape = |columns: &[(&str, CellKind)]| {
        Shape::from(
            columns
                .iter()
                .map(|&(name, kind)| ShapeColumn {
                    name: name.to_owned().into(),
                    kind,
                })
                .collect::<Vec<_>>(),
        )
    };
    let id = ("id", CellKind::Node);
    let source = if starts.first().is_some_and(|row| row.len() == 2) {
        shape(&[id, ("payload", CellKind::Number)])
    } else {
        shape(&[id])
    };
    let edge = shape(&[("parent", CellKind::Node), ("child", CellKind::Node)]);
    let domain = shape(&[id]);
    let input = TestTable::from_rows(&source, starts);
    let edges = TestTable::from_rows(
        &edge,
        &edges.iter().map(<[_; 2]>::as_slice).collect::<Vec<_>>(),
    );
    let allowed = TestTable::from_rows(&domain, allowed);
    let axis = OperatorCall::Axis(AxisArguments {
        from: 0.into(),
        relation: 1.into(),
        domain: 2.into(),
        direction,
        exists: ExistsMark::Unmarked,
    });
    let mut work = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &axis,
        [0, 1, 2].map(|slot| PlanInput::Relation(slot.into())),
        &[source, edge, domain],
        vec![input, edges, allowed],
        Off,
    )
    .expect("valid computed traversal");
    let NodeTable::Materialized(table) =
        test_worker::execute(&mut work).expect("computed traversal")
    else {
        panic!("computed traversal must produce rows");
    };
    table.rows_as_words()
}

#[test]
fn computed_descendants_retain_payloads_and_stay_in_the_source_file() {
    let simple = computed_axis(
        Direction::Descendant,
        &[&[1]],
        &[[1, 2], [2, 3]],
        &[&[1], &[2], &[3]],
    );
    crate::cases::check(
        COMPUTED,
        "descendants_are_appended",
        &vec![vec![1, 2], vec![1, 3]],
        &simple,
    );
    let mut outputs = Vec::new();
    let mut expected_walks = Vec::new();
    for unrelated in [0_u64, 64, 4096] {
        for cycle in [false, true] {
            let mut edges = vec![[1, 4], [4, 2], [1, 3]];
            if cycle {
                edges.push([2, 1]);
            }
            edges.extend(
                (1..=unrelated)
                    .map(|position| [OTHER_FILE | position, OTHER_FILE | (position + 1)]),
            );
            let actual = computed_axis(
                Direction::Descendant,
                &[&[1, 11], &[1, 22]],
                &edges,
                &[&[1], &[2], &[3]],
            );
            let expected = if cycle {
                vec![
                    vec![1, 11, 3],
                    vec![1, 11, 2],
                    vec![1, 11, 1],
                    vec![1, 22, 3],
                    vec![1, 22, 2],
                    vec![1, 22, 1],
                ]
            } else {
                vec![
                    vec![1, 11, 3],
                    vec![1, 11, 2],
                    vec![1, 22, 3],
                    vec![1, 22, 2],
                ]
            };
            outputs.push((unrelated, cycle, actual));
            expected_walks.push((unrelated, cycle, expected));
        }
    }
    crate::cases::check(
        COMPUTED,
        "sparse_computed_walk_work_is_rooted",
        &expected_walks,
        &outputs,
    );
}

#[test]
fn succeeds() {
    let edges = [[1, 3], [1, 2], [2, 4], [1, 4], [3, 5], [4, 6], [5, 6]];
    for (label, direction, start, even, main_order, released_order) in [
        (
            "an_axis_answers_the_parents_in_edge_order",
            Direction::Parent,
            4,
            false,
            &[2, 1][..],
            &[2, 1][..],
        ),
        (
            "an_axis_answers_the_children_in_edge_order",
            Direction::Child,
            1,
            false,
            &[3, 2, 4][..],
            &[3, 2, 4][..],
        ),
        (
            "an_axis_answers_the_ancestors_breadth_first",
            Direction::Ancestor,
            6,
            false,
            &[4, 5, 2, 1, 3][..],
            &[4, 5, 3, 1, 2][..],
        ),
        (
            "an_axis_answers_the_descendants_breadth_first",
            Direction::Descendant,
            1,
            false,
            &[3, 2, 4, 5, 6][..],
            &[3, 2, 4, 6, 5][..],
        ),
        (
            "the_nearest_ancestor_is_the_first_the_domain_admits",
            Direction::NearestAncestor,
            6,
            true,
            &[4][..],
            &[4][..],
        ),
        (
            "an_axis_admits_only_what_its_domain_holds",
            Direction::Descendant,
            1,
            true,
            &[2, 4, 6][..],
            &[2, 4, 6][..],
        ),
    ] {
        let domain = (1..=6)
            .filter(|id| !even || id % 2 == 0)
            .map(|id| [id])
            .collect::<Vec<_>>();
        let rows = computed_axis(
            direction,
            &[&[start]],
            &edges,
            &domain.iter().map(<[_; 1]>::as_slice).collect::<Vec<_>>(),
        );
        let expected = released_order
            .iter()
            .map(|&id| vec![start, id])
            .collect::<Vec<_>>();
        // The two original engines emit the same relatives, with distinct deep-walk encounter order.
        let mut main_set = main_order.to_vec();
        let mut reached = rows
            .iter()
            .map(|row| *row.last().expect("the related node"))
            .collect::<Vec<_>>();
        main_set.sort_unstable();
        reached.sort_unstable();
        assert_eq!(main_set, reached, "{label}");
        crate::cases::check(ORIGINAL, label, &expected, &rows);
    }
}

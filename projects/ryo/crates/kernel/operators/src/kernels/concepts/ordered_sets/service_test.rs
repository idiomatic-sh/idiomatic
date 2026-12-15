//! Verify ordered-pair and set-algebra kernels execute against worker buffers.
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort as _;
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;

#[test]
fn runs_ordered_and_set_kernels_end_to_end() {
    fn check_types<Tree, Words, Prefix>(_: Tree, _: Words, _: Prefix)
    where
        Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
        Prefix: ryo_operators::prefix::interface::PrefixServicePort,
        Words: ryo_symbols::intern::interface::InternServicePort,
    {
        type Eval<'a, D, Tree, Prefix> = crate::kernels::types::Evaluation<
            'a,
            crate::RunService<
                crate::KernelsService<crate::CompareService<Off>, Off, D>,
                crate::StopsService<Off, Prefix>,
                Off,
            >,
            crate::test_tables::Store,
            crate::test_worker::Inputs<Tree>,
            crate::test_worker::Context<D>,
        >;
        assert_ne!(
            std::any::type_name_of_val(&|run: &mut Eval<'_, Words, Tree, Prefix>,
                                         node,
                                         step,
                                         sources| {
                crate::test_worker::kernels(ryo_symbols::factory::new(Off), Off)
                    .union_many(run, node, step, sources)
            }),
            ""
        );
        assert_ne!(
            std::any::type_name_of_val(
                &|run: &mut Eval<'_, Words, Tree, Prefix>,
                  node,
                  args,
                  left: &crate::test_tables::TestReader<'_>,
                  right: &crate::test_tables::TestReader<'_>| {
                    crate::test_worker::kernels(ryo_symbols::factory::new(Off), Off)
                        .finish_antijoin(run, node, args, left, right, None)
                }
            ),
            ""
        );
    }
    let tree = crate::builder::empty_tree();
    let prefix = crate::builder::prefix(Off, &tree);
    check_types(tree, ryo_symbols::factory::new(Off), prefix);
    for name in [
        OperatorName::Union,
        OperatorName::Antijoin,
        OperatorName::AsOf,
        OperatorName::OrderedMatch,
    ] {
        let mut work = workload(name, 4, Off).expect("workload builds");
        let output = execute(&mut work).expect("kernel executes");
        assert!(matches!(
            output,
            NodeTable::Materialized(_) | NodeTable::Empty
        ));
    }
}

/// Both set operators align the right input and publish distinct left rows in encounter order.
#[test]
fn membership_partitions_the_left_rows() {
    for (name, expected) in [
        (OperatorName::Intersection, [0, 1]),
        (OperatorName::Difference, [2, 3]),
    ] {
        let mut work = workload(name, 4, Off).expect("left input binds");
        let right = workload(name, 2, Off).expect("right input binds");
        work.input.tables[1] = right.input.tables[1].clone();
        let NodeTable::Materialized(table) = execute(&mut work).expect("membership executes")
        else {
            panic!("missing {name:?} output");
        };
        let left = work.input.tables[0].rows_as_words();
        assert_eq!(
            table.rows_as_words(),
            expected.map(|index: usize| left[index].clone())
        );
    }
}

/// Literal rows and two pairing strategies publish distinct field lists and values.
#[test]
fn rows_and_ordered_pairs_publish_their_written_columns() {
    for (name, columns, expected) in [
        (
            OperatorName::AsOf,
            vec!["origin", "peer"],
            vec![vec![0, 0], vec![2, 2], vec![1, 1], vec![3, 3]],
        ),
        (
            OperatorName::OrderedMatch,
            vec!["origin", "peer"],
            vec![vec![0, 1], vec![2, 3]],
        ),
        (
            OperatorName::Rows,
            vec!["text"],
            vec![vec![1], vec![2], vec![3], vec![4]],
        ),
    ] {
        let kit = instrumentation::recording::Recorder::default();
        let mut work = workload(name, 4, kit.clone()).expect("workload binds");
        let NodeTable::Materialized(table) = execute(&mut work).expect("worker succeeds") else {
            panic!("missing {name:?} rows")
        };
        assert!(table.names().eq(columns));
        assert_eq!(table.rows_as_words(), expected, "{name:?}");
        let snapshot = kit.snapshot().expect("closed kernel spans");
        let points = &snapshot.threads[&std::thread::current().id()].points;
        let point = "ryo_operators::kernels::concepts::ordered_sets::service::as_of";
        if name == OperatorName::AsOf {
            assert_eq!(points[point].calls, 1);
            assert_eq!(points[point].outcomes["Succeeded"], 1);
        } else {
            assert!(!points.contains_key(point));
        }
    }
}

//! Original graph behavior through borrowed table columns and a real table writer.
use crate::cases::Recipe;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexServicePort as _;
use crate::kernels::concepts::graph_index_binding::interface::GraphPublishServicePort as _;
use crate::kernels::concepts::graph_read_binding::interface_test as graph_reads;
use crate::kernels::schema::{Destinations, Endpoints, GraphScratch};
use crate::operator_catalog::collections::operators::interface::OperatorsItem as _;
use crate::test_tables::{TestTable, TestWriter};
use crate::{
    operands::types::EdgeKeys, operator_catalog::errors::NoColumnNamedFault,
    operator_catalog::errors::OperatorFault, operator_catalog::types::EdgeArguments,
    operator_catalog::types::OperatorName,
};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use std::collections::BTreeSet;

/// The writable result is deliberately a different handle from the original rows.
fn evaluate_at(
    input: &Shape,
    destination: &str,
    edges: &[&[u64]],
    keys: &[&str],
    scratch: &mut GraphScratch,
) -> Result<(Shape, Vec<Vec<u64>>), OperatorFault> {
    let source = TestTable::from_rows(input, edges);
    let arguments = EdgeArguments {
        edges: 0.into(),
        source: "from".to_owned().into(),
        destination: destination.to_owned().into(),
        keys: EdgeKeys::Written(keys.iter().map(|name| (*name).to_owned().into()).collect()),
    };
    let result = super::factory::new(&arguments).shape(&[input])?;
    let mut output = TestWriter::new(&result);
    let partitions = match &arguments.keys {
        EdgeKeys::Written(names) => names.as_slice(),
        EdgeKeys::Unwritten => &[],
    };
    graph_reads::index(&graph_reads::worker(), &source.reader(), &mut *scratch)
        .index_graph(
            Endpoints {
                start: &arguments.source,
                end: &arguments.destination,
            },
            partitions,
            input,
            Destinations::Reachable,
        )
        .and_then(|columns| {
            graph_reads::publish(&graph_reads::worker(), scratch, &columns, &mut output)
                .write_graph(Destinations::Reachable)
        })?;
    Ok((result, output.finish().rows_as_words()))
}

const CLOSURE: &str =
    "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/closure/test.rs";
/// The endpoint and partition kinds are independent of the physical number of rows.
fn typed(kinds: &[CellKind]) -> Shape {
    ["from", "to", "first", "second"]
        .into_iter()
        .zip(kinds)
        .map(|(name, &kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .collect::<Vec<_>>()
        .into()
}

type PairList = &'static [[u64; 2]];
const CHAIN: &[PairList] = &[&[[1, 2], [1, 3], [2, 3]]];
const REACHED: &[PairList] = &[&[[1, 2], [1, 3], [1, 4], [2, 3]]];
const CYCLE: &[PairList] = &[&[[1, 1], [1, 2], [2, 1], [2, 2]]];
const DISCONNECTED: &[PairList] = &[&[[1, 2], [1, 5], [3, 4]]];
const SUCCESSIVE: &[PairList] = &[&[[1, 2], [1, 3], [1, 4], [2, 3]], &[[5, 6]], &[]];
const CASES: &[(&str, &[PairList], &[PairList])] = &[
    (
        "every_reachable_pair_is_listed",
        &[&[[1, 2], [2, 3]]],
        CHAIN,
    ),
    (
        "interleaved_sources_emit_each_pair_once",
        &[&[[1, 2], [2, 3], [1, 4]]],
        REACHED,
    ),
    (
        "source_permutations_preserve_pairs",
        &[&[[1, 2], [2, 3], [1, 4]]],
        REACHED,
    ),
    (
        "source_permutation_021_preserves_pairs",
        &[&[[1, 2], [1, 4], [2, 3]]],
        REACHED,
    ),
    (
        "source_permutation_102_preserves_pairs",
        &[&[[2, 3], [1, 2], [1, 4]]],
        REACHED,
    ),
    (
        "source_permutation_120_preserves_pairs",
        &[&[[2, 3], [1, 4], [1, 2]]],
        REACHED,
    ),
    (
        "source_permutation_201_preserves_pairs",
        &[&[[1, 4], [1, 2], [2, 3]]],
        REACHED,
    ),
    (
        "source_permutation_210_preserves_pairs",
        &[&[[1, 4], [2, 3], [1, 2]]],
        REACHED,
    ),
    (
        "duplicate_edges_preserve_pairs",
        &[&[[1, 2], [1, 2], [2, 3], [1, 4]]],
        REACHED,
    ),
    (
        "a_trailing_duplicate_edge_preserves_pairs",
        &[&[[1, 2], [2, 3], [1, 4], [1, 2]]],
        REACHED,
    ),
    (
        "cycles_include_only_reachable_reflexive_pairs",
        &[&[[1, 2], [2, 1], [1, 2], [1, 1]]],
        CYCLE,
    ),
    (
        "disconnected_acyclic_sources_have_no_reflexive_pairs",
        &[&[[1, 2], [3, 4], [1, 5]]],
        DISCONNECTED,
    ),
    (
        "empty_actual_owner_keeps_its_output_empty",
        &[&[[1, 2], [2, 3], [1, 4]], &[[5, 6]], &[]],
        SUCCESSIVE,
    ),
];
#[test]
fn closure_succeeds() {
    let mut scratch = GraphScratch::default();
    let input = typed(&[CellKind::Number; 2]);
    for &(name, requests, expected) in CASES {
        let mut observed = Vec::new();
        for request in requests {
            let edges = request.iter().map(<[u64; 2]>::as_slice).collect::<Vec<_>>();
            let (answer, mut rows) =
                evaluate_at(&input, "to", &edges, &[], &mut scratch).expect("numeric closure");
            assert_eq!(answer, input);
            rows.sort_unstable();
            observed.push(rows);
        }
        let expected = expected
            .iter()
            .map(|run| run.iter().map(|row| row.to_vec()).collect::<Vec<_>>())
            .collect();
        crate::cases::check(CLOSURE, name, &expected, &observed);
    }
    let fan = (0..1024)
        .flat_map(|n| [[0, 2 * n + 1], [2 * n + 1, 2 * n + 2]])
        .collect::<Vec<_>>();
    let edges = fan.iter().map(<[u64; 2]>::as_slice).collect::<Vec<_>>();
    let (_, rows) = evaluate_at(&input, "to", &edges, &[], &mut scratch).expect("fan");
    let sources = rows
        .iter()
        .filter_map(|row| row.first())
        .collect::<BTreeSet<_>>();
    let distinct = rows.iter().collect::<BTreeSet<_>>();
    crate::cases::check(
        CLOSURE,
        "interleaved_work_and_output_are_bounded",
        &(1025, 3072, 6144, 3072),
        &(
            sources.len(),
            rows.len(),
            rows.iter().map(Vec::len).sum::<usize>(),
            distinct.len(),
        ),
    );
}

#[test]
fn closure_refuses() {
    let input = typed(&[CellKind::Number; 2]);
    let result = evaluate_at(
        &input,
        "sixth",
        &[&[1, 2]],
        &[],
        &mut GraphScratch::default(),
    )
    .expect_err("missing sixth column");
    crate::cases::check(
        CLOSURE,
        "a_missing_column_is_refused",
        &OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
            name: "sixth".to_owned().into(),
            shape: input,
        })),
        &result,
    );
}

const PARTITIONS: &str = "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/closure_partitions/test.rs";
type Request = (
    usize,
    &'static [&'static [u64]],
    &'static [&'static str],
    &'static [u64],
);
const PARTITION_CASES: &[(&str, &[Request])] = &[
    (
        "partitions_are_independent",
        &[(
            3,
            &[&[1, 2, 10], &[2, 3, 20], &[2, 4, 10], &[1, 2, 10]],
            &["first"],
            &[10, 1, 2, 10, 1, 4, 10, 2, 4, 20, 2, 3],
        )],
    ),
    (
        "multiple_keys_keep_output_order",
        &[(
            4,
            &[
                &[1, 2, 10, 100],
                &[2, 3, 10, 200],
                &[2, 4, 10, 100],
                &[1, 1, 20, 100],
            ],
            &["second", "first"],
            &[
                100, 10, 1, 2, 100, 10, 1, 4, 100, 10, 2, 4, 100, 20, 1, 1, 200, 10, 2, 3,
            ],
        )],
    ),
    (
        "partitioned_cycles_and_starts",
        &[(
            3,
            &[
                &[1, 2, 10],
                &[1, 3, 20],
                &[2, 1, 10],
                &[4, 5, 10],
                &[1, 2, 10],
                &[3, 3, 20],
                &[1, 4, 10],
            ],
            &["first"],
            &[
                10, 1, 1, 10, 1, 2, 10, 1, 4, 10, 1, 5, 10, 2, 1, 10, 2, 2, 10, 2, 4, 10, 2, 5, 10,
                4, 5, 20, 1, 3, 20, 3, 3,
            ],
        )],
    ),
    (
        "partitioned_empty_and_unpartitioned_owners_keep_exact_outputs",
        &[
            (
                3,
                &[&[1, 2, 10], &[2, 3, 20]],
                &["first"],
                &[10, 1, 2, 20, 2, 3],
            ),
            (2, &[&[1, 2], &[2, 3]], &[], &[1, 2, 1, 3, 2, 3]),
            (3, &[], &["first"], &[]),
            (3, &[&[8, 9, 30]], &["first"], &[30, 8, 9]),
            (2, &[&[1, 2], &[2, 3]], &[], &[1, 2, 1, 3, 2, 3]),
        ],
    ),
];
#[test]
fn closure_partitions_succeeds() {
    let mut scratch = GraphScratch::default();
    let file = typed(&[CellKind::Node, CellKind::Node, CellKind::File]);
    let (file_shape, mut file_rows) = evaluate_at(
        &file,
        "to",
        &[&[1, 2, 10], &[2, 3, 20]],
        &["first"],
        &mut scratch,
    )
    .expect("file partitions");
    let kinds = file_shape
        .as_ref()
        .iter()
        .map(|column| column.kind)
        .collect::<Vec<_>>();
    file_rows.sort_unstable();
    crate::cases::check(
        PARTITIONS,
        "file_partitions_keep_reused_node_ids_separate",
        &(
            vec![CellKind::File, CellKind::Node, CellKind::Node],
            vec![vec![10, 1, 2], vec![20, 2, 3]],
        ),
        &(kinds, file_rows),
    );
    for &(name, requests) in PARTITION_CASES {
        let mut actual = Vec::new();
        let mut wanted = Vec::new();
        for &(width, edges, keys, expected) in requests {
            let input = typed(&vec![CellKind::Number; width]);
            let (shape, mut rows) =
                evaluate_at(&input, "to", edges, keys, &mut scratch).expect("valid request");
            let output_width = 2 + keys.len();
            assert_eq!(
                shape
                    .as_ref()
                    .iter()
                    .map(|column| column.kind)
                    .collect::<Vec<_>>(),
                vec![CellKind::Number; output_width]
            );
            rows.sort_unstable();
            actual.push(rows);
            wanted.push(
                expected
                    .chunks_exact(output_width)
                    .map(<[u64]>::to_vec)
                    .collect::<Vec<_>>(),
            );
        }
        crate::cases::check(PARTITIONS, name, &wanted, &actual);
    }
    let edges = [[1, 2], [2, 3], [1, 4]]
        .into_iter()
        .flat_map(|[from, to]| (0..2048).map(move |group| [from, to, group]))
        .collect::<Vec<_>>();
    let borrowed = edges.iter().map(<[u64; 3]>::as_slice).collect::<Vec<_>>();
    let (_, rows) = evaluate_at(
        &typed(&[CellKind::Number; 3]),
        "to",
        &borrowed,
        &["first"],
        &mut scratch,
    )
    .expect("tiny partitions");
    let distinct = rows.iter().collect::<BTreeSet<_>>();
    crate::cases::check(
        PARTITIONS,
        "many_tiny_partitions_bound_work_and_output",
        &(8192, 8192),
        &(rows.len(), distinct.len()),
    );
}

#[test]
fn closure_partitions_refuses() {
    for (name, width, key, missing) in [
        (
            "empty_partition_input_checks_endpoint_columns",
            1,
            "from",
            "to",
        ),
        (
            "empty_partition_input_still_checks_columns",
            2,
            "tenth",
            "tenth",
        ),
    ] {
        let input = typed(&vec![CellKind::Number; width]);
        let result = evaluate_at(&input, "to", &[], &[key], &mut GraphScratch::default())
            .expect_err("unavailable declared column");
        crate::cases::check(
            PARTITIONS,
            name,
            &OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
                name: missing.to_owned().into(),
                shape: input,
            })),
            &result,
        );
    }
}

#[test]
fn domain_closure_service_test_succeeds() {
    const OWNER: &str = "crates/ryo/crates/operators/src/domain/closure/service_test.rs";
    let number = CellKind::Number;
    let input = typed(&[number; 4]);
    let mut scratch = GraphScratch::default();
    let edges: &[&[u64]] = &[&[1, 2, 0, 3], &[2, 4, 0, 8]];
    let (schema, mut rows) = evaluate_at(&input, "to", edges, &["second"], &mut scratch).unwrap();
    assert_eq!(
        schema
            .as_ref()
            .iter()
            .map(|col| col.name.as_ref())
            .collect::<Vec<_>>(),
        ["second", "from", "to"]
    );
    rows.sort_unstable();
    crate::cases::check(
        OWNER,
        "a_closure_reaches_within_its_keys",
        &vec![vec![3, 1, 2], vec![8, 2, 4]],
        &rows,
    );
    let (_, mut unkeyed) = evaluate_at(&input, "to", edges, &[], &mut scratch).unwrap();
    unkeyed.sort_unstable();
    crate::cases::check(
        OWNER,
        "an_unkeyed_closure_is_one_partition",
        &vec![vec![1, 2], vec![1, 4], vec![2, 4]],
        &unkeyed,
    );
}

#[test]
fn domain_physical_plan_collections_kernels_reach_item_test_succeeds() {
    crate::cases::check(
        "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/reach/item_test.rs",
        "a_union_does_not_run_it",
        &Ok(false),
        &crate::test_dispatch::union_entered("operators.kernel.closure"),
    );
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        crate::cases::sample!(Closure, super::factory::new),
        OperatorName::Closure,
        &[0],
        crate::cases::projected(&[("parent", CellKind::Node), ("child", CellKind::Node)]),
        Recipe::Read,
    );
}

//! Kernel publication and worker graph reuse on disjoint tables.
use super::schema::{Destinations, Endpoints, GraphScratch};
use super::types::KernelOutcome;
use crate::kernels::concepts::graph_index_binding::interface::ComponentEdgesServicePort as _;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexServicePort as _;
use crate::kernels::concepts::graph_index_binding::interface::GraphPublishServicePort as _;
use crate::kernels::concepts::graph_index_binding::interface::SeededWalkServicePort as _;
use crate::kernels::concepts::graph_output::interface::GraphOutputServicePort as _;
use crate::kernels::concepts::graph_read_binding::interface_test as graph_reads;

use crate::kernels::concepts::storage::schema::GraphFault;
use crate::kernels::schema::Destinations as KernelsDestinations;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort as _;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::types::{NodeTable, TableHandle};
use crate::test_tables::{PORTS, PortCall, Store, TestTable, TestWriter};
use rustc_hash::FxHasher;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ColumnName, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::hash::Hasher as _;
use std::sync::Arc;

#[cfg(test)]
mod adjacency;

#[test]
fn an_empty_publication_and_a_missing_result_have_distinct_statuses() {
    let empty = KernelOutcome::<u8>::from((3_u64.into(), NodeTable::Empty));
    let missing = KernelOutcome::<u8>::from((4_u64.into(), NodeTable::Absent));
    assert_eq!(empty.as_ref(), &Ok(()));
    assert_eq!(missing.as_ref(), &Err(OperatorFault::NotRun));
    assert!(matches!(empty.output, NodeTable::Empty));
    assert!(matches!(missing.output, NodeTable::Absent));
    assert_eq!(u64::from(empty.rows_in), 3);
    assert_eq!(u64::from(missing.rows_in), 4);
}

#[test]
fn a_materialized_result_transfers_owned_storage_and_retains_accounting() {
    let table = vec![3_u8, 5];
    let original = table.as_ptr();
    let outcome = KernelOutcome::from((7_u64.into(), NodeTable::Materialized(table)));
    assert_eq!(outcome.as_ref(), &Ok(()));
    assert_eq!(u64::from(outcome.rows_in), 7);
    let NodeTable::Materialized(TableHandle::Owned(rows)) = outcome.output else {
        panic!("a replacement kernel must transfer its table to the worker");
    };
    assert_eq!(rows, [3, 5]);
    assert_eq!(rows.as_ptr(), original);
}

#[test]
fn a_refusal_preserves_the_fault_without_publishing_or_counting_rows() {
    let outcome = KernelOutcome::<u8>::from(OperatorFault::Interrupted);
    assert_eq!(outcome.as_ref(), &Err(OperatorFault::Interrupted));
    assert_eq!(u64::from(outcome.rows_in), 0);
    assert!(matches!(outcome.output, NodeTable::Absent));
}

#[test]
fn repeated_worker_discards_prior_memberships() {
    let [start, end]: [ColumnName; 2] =
        ["source", "destination"].map(|name| name.to_owned().into());
    let shape: Shape = [start.clone(), end.clone()]
        .map(|name| ShapeColumn {
            name,
            kind: CellKind::Number,
        })
        .to_vec()
        .into();
    let mut worker = GraphScratch::default();
    let self_loop = [7, 7];
    let one_way = [7, 8];
    let cases = [
        (&[self_loop.as_slice()][..], vec![vec![7, 7]]),
        (&[one_way.as_slice()][..], Vec::new()),
        (&[][..], Vec::new()),
    ];
    for (input, expected) in cases {
        let table = TestTable::from_rows(&shape, input);
        let mut writer = TestWriter::new(&shape);
        graph_reads::edges(&graph_reads::worker(), &table.reader())
            .component_edges(
                Endpoints {
                    start: &start,
                    end: &end,
                },
                &shape,
            )
            .and_then(|edges| writer.emit_components(&mut worker.components, edges))
            .unwrap();
        assert_eq!(writer.finish().rows_as_words(), expected);
    }
}

#[test]
fn seeded_walk_uses_only_the_selected_partition_and_preserves_direction() {
    let [start, end, file]: [ColumnName; 3] =
        ["source", "destination", "file"].map(|name| name.to_owned().into());
    let shape: Shape = [start.clone(), end.clone(), file.clone()]
        .map(|name| ShapeColumn {
            name,
            kind: CellKind::Number,
        })
        .to_vec()
        .into();
    let table = TestTable::from_rows(
        &shape,
        &[
            &[1, 2, 9],
            &[1, 3, 9],
            &[1, 3, 9],
            &[3, 1, 9],
            &[2, 4, 9],
            &[1, 5, 8],
        ],
    );
    let store = Store::<true>::default();
    let reader = store.read(&table);
    let address = Arc::as_ptr(table.as_ref()).addr();
    let mut worker = GraphScratch::default();
    for (source, destination, asked, expected) in [
        (&start, &end, 1, vec![2, 3, 1, 4]),
        (&end, &start, 1, vec![3, 1]),
        (&end, &start, 4, vec![2, 1, 3]),
        (&end, &start, 5, vec![]),
    ] {
        let _old = PORTS.replace(Some(Vec::new()));
        let column = graph_reads::index(&graph_reads::worker(), &reader, &mut worker)
            .index_graph(
                Endpoints {
                    start: source,
                    end: destination,
                },
                std::slice::from_ref(&file),
                &shape,
                KernelsDestinations::Reachable,
            )
            .unwrap();
        for _ in 0_i32..2_i32 {
            let mut words = Vec::new();
            graph_reads::walk(&graph_reads::worker(), &mut worker, &column, |w| {
                words.push(u64::from(w));
            })
            .reachable_from(&[CellWord::from(9_u64)], CellWord::from(asked))
            .unwrap();
            assert_eq!(words, expected);
        }
        let wrong_partition_err =
            graph_reads::walk(&graph_reads::worker(), &mut worker, &column, |_| {
                panic!("wrong partition produced a row")
            })
            .reachable_from(&[], CellWord::from(asked))
            .expect_err("wrong partition must fail");
        assert!(matches!(wrong_partition_err, GraphFault::ShapeMismatch));
        assert!(
            !format!("{wrong_partition_err:?}").is_empty(),
            "partition failure must report a diagnostic"
        );
        let calls = PORTS.take().expect("seeded graph input trace");
        assert_eq!(calls.len(), 3, "{calls:?}");
        for field in 0_u32..3 {
            assert!(
                calls.contains(&PortCall::Column(address, field.into())),
                "{calls:?}"
            );
        }
    }
}

#[test]
fn reindexing_the_same_origin_discards_prior_destination_positions() {
    let names = ["source", "destination"].map(|text| ColumnName::from(text.to_owned()));
    let shape: Shape = names
        .clone()
        .map(|name| ShapeColumn {
            name,
            kind: CellKind::Number,
        })
        .to_vec()
        .into();
    let mut worker = GraphScratch::default();
    for (rows, expected) in [
        (vec![&[1, 2][..], &[2, 3]], vec![2_u64, 3]),
        (vec![&[1, 8][..], &[9, 10]], vec![8_u64]),
    ] {
        let table = TestTable::from_rows(&shape, &rows);
        let reader = table.reader();
        let destination = graph_reads::index(&graph_reads::worker(), &reader, &mut worker)
            .index_graph(
                Endpoints {
                    start: &names[0],
                    end: &names[1],
                },
                &[],
                &shape,
                KernelsDestinations::Reachable,
            )
            .unwrap();
        for _ in 0_u8..2 {
            let mut actual = Vec::new();
            graph_reads::walk(&graph_reads::worker(), &mut worker, &destination, |word| {
                actual.push(u64::from(word));
            })
            .reachable_from(&[], 1_u64.into())
            .unwrap();
            assert_eq!(actual, expected);
        }
    }
}

#[test]
fn zero_width_projected_results_retain_their_row_count() {
    let shape = Shape::from(Vec::new());
    let mut writer = TestWriter::new(&shape);
    for _ in 0_i32..3_i32 {
        writer.project_row(ProjectedRow {
            kinds: std::iter::empty::<()>().map(|()| panic!("zero-width row has no kinds")),
            values: std::iter::empty::<()>().map(|()| panic!("zero-width row has no cells")),
        });
    }
    assert_eq!(
        writer.finish().rows_as_words(),
        [Vec::<u64>::new(), Vec::new(), Vec::new()]
    );
}

#[test]
fn distinct_middle_keys_survive_a_full_partition_hash_collision() {
    #[cfg(target_pointer_width = "64")]
    let correction = 0_u64.wrapping_sub(0xf135_7aea_2e62_a9c5);
    #[cfg(target_pointer_width = "32")]
    let correction = u64::from(0_u32.wrapping_sub(0x93d7_65dd_u32.wrapping_pow(2)));
    let left = [0, 0, 0, 7, 19];
    let right = [0, 1, correction, 7, 19];
    let hash = |words: &[u64]| {
        let mut hasher = FxHasher::default();
        for word in words {
            hasher.write_u64(*word);
        }
        hasher.finish()
    };
    assert_eq!(hash(&left), hash(&right));
    let [start, end]: [ColumnName; 2] =
        ["source", "destination"].map(|name| name.to_owned().into());
    let keys = ["a", "b", "c", "d", "e"].map(|name| ColumnName::from(name.to_owned()));
    let shape = Shape::from(
        keys.iter()
            .chain([&start, &end])
            .map(|name| ShapeColumn {
                name: name.clone(),
                kind: CellKind::Number,
            })
            .collect::<Vec<_>>(),
    );
    let first = [left.as_slice(), &[1, 2]].concat();
    let second = [right.as_slice(), &[1, 3]].concat();
    let rows = TestTable::from_rows(&shape, &[&first, &second, &first]);
    let reader = rows.reader();
    let mut scratch = GraphScratch::default();
    let bound = graph_reads::index(&graph_reads::worker(), &reader, &mut scratch)
        .index_graph(
            Endpoints {
                start: &start,
                end: &end,
            },
            &keys,
            &shape,
            KernelsDestinations::Reachable,
        )
        .unwrap();
    for (key, expected) in [(left, 2_u64), (right, 3_u64)] {
        let mut found = Vec::new();
        graph_reads::walk(&graph_reads::worker(), &mut scratch, &bound, |word| {
            found.push(u64::from(word));
        })
        .reachable_from(&key.map(Into::into), 1.into())
        .unwrap();
        assert_eq!(found, [expected]);
    }
}

#[test]
fn empty_edge_table_traverses_and_indexes_once_per_column() {
    let [start, end]: [ColumnName; 2] =
        ["source", "destination"].map(|name| name.to_owned().into());
    let keys = ["part", "source"].map(|name| ColumnName::from(name.to_owned()));
    let shape = Shape::from(
        ["part", "source", "destination", "unused"]
            .into_iter()
            .map(|name| ShapeColumn {
                name: name.to_owned().into(),
                kind: CellKind::Number,
            })
            .collect::<Vec<_>>(),
    );
    let output_shape = Shape::from(
        ["part", "source", "source_out", "destination"]
            .into_iter()
            .map(|name| ShapeColumn {
                name: name.to_owned().into(),
                kind: CellKind::Number,
            })
            .collect::<Vec<_>>(),
    );
    let empty = TestTable::from_rows(&shape, &[]);
    let store = Store::<true>::default();
    let address = Arc::as_ptr(empty.as_ref()).addr();
    let mut scratch = GraphScratch::default();

    let _old = PORTS.replace(Some(Vec::new()));
    let mut writer = TestWriter::new(&output_shape);
    graph_reads::index(&graph_reads::worker(), &store.read(&empty), &mut scratch)
        .index_graph(
            Endpoints {
                start: &start,
                end: &end,
            },
            &keys,
            &shape,
            Destinations::Reachable,
        )
        .and_then(|columns| {
            graph_reads::publish(&graph_reads::worker(), &mut scratch, &columns, &mut writer)
                .write_graph(Destinations::Reachable)
        })
        .expect("empty traverse succeeds");
    let opened_columns = |calls: &[PortCall]| {
        let mut columns = calls
            .iter()
            .filter_map(|call| {
                if let PortCall::Column(id, column) = call
                    && *id == address
                {
                    Some(u32::from(*column))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        columns.sort_unstable();
        columns
    };
    let calls = PORTS.take().expect("trace started");
    assert_eq!(writer.finish().rows_as_words(), Vec::<Vec<u64>>::new());
    assert!(!calls.contains(&PortCall::Cell(address)));
    assert_eq!(opened_columns(&calls), [0, 1, 2]);

    let _prior = PORTS.replace(Some(Vec::new()));
    let reader = store.read(&empty);
    let bound = graph_reads::index(&graph_reads::worker(), &reader, &mut scratch)
        .index_graph(
            Endpoints {
                start: &start,
                end: &end,
            },
            &keys,
            &shape,
            Destinations::Reachable,
        )
        .expect("empty index succeeds");
    let mut reached = Vec::new();
    graph_reads::walk(&graph_reads::worker(), &mut scratch, &bound, |word| {
        reached.push(u64::from(word));
    })
    .reachable_from(&[1.into(), 1.into()], 1.into())
    .expect("empty lookup succeeds");
    let index_calls = PORTS.take().expect("trace started");
    assert_eq!(reached, Vec::<u64>::new());
    assert!(!index_calls.contains(&PortCall::Cell(address)));
    assert_eq!(opened_columns(&index_calls), [0, 1, 2]);
}

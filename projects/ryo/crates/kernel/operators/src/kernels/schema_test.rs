//! Direct proof of worker graph reuse on disjoint tables.
use crate::kernels::concepts::graph_index::interface::GraphIndexServicePort as _;
use crate::kernels::concepts::graph_output::interface::GraphOutputServicePort as _;
use crate::operator_catalog::concepts::row_output::interface::RowOutputServicePort as _;
#[cfg(test)]
mod adjacency;
use super::schema::{Endpoints, GraphScratch};
use crate::test_tables::{TestTable, TestWriter};
use ryo_table::{
    table::{
        schema::Shape,
        types::{CellKind, ShapeColumn},
    },
    table_write::interface::TableWriteServicePort as _,
};

#[test]
fn repeated_worker_discards_prior_memberships() {
    let [start, end]: [ryo_table::table::types::ColumnName; 2] =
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
        table
            .reader()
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
    use crate::kernels::concepts::traversal::service::reachable_from;
    use crate::test_tables::{PORTS, PortCall, Store};
    use ryo_table::{
        table::types::{CellWord, ColumnName},
        worker_tables::interface::WorkerTablesServicePort as _,
    };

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
    let address = std::sync::Arc::as_ptr(table.as_ref()).addr();
    let mut worker = GraphScratch::default();
    for (source, destination, asked, expected) in [
        (&start, &end, 1, vec![2, 3, 1, 4]),
        (&end, &start, 1, vec![3, 1]),
        (&end, &start, 4, vec![2, 1, 3]),
        (&end, &start, 5, vec![]),
    ] {
        let _old = PORTS.replace(Some(Vec::new()));
        let column = reader
            .index_graph(
                &mut worker,
                Endpoints {
                    start: source,
                    end: destination,
                },
                std::slice::from_ref(&file),
                &shape,
                crate::kernels::schema::Destinations::Reachable,
            )
            .unwrap();
        for _ in 0_i32..2_i32 {
            let mut words = Vec::new();
            reachable_from(
                &mut worker,
                &column,
                &[CellWord::from(9_u64)],
                CellWord::from(asked),
                |w| words.push(u64::from(w)),
            )
            .unwrap();
            assert_eq!(words, expected);
        }
        let wrong_partition_err =
            reachable_from(&mut worker, &column, &[], CellWord::from(asked), |_| {
                panic!("wrong partition produced a row")
            })
            .expect_err("wrong partition must fail");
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
    use crate::kernels::concepts::traversal::service::reachable_from;
    let names = ["source", "destination"]
        .map(|text| ryo_table::table::types::ColumnName::from(text.to_owned()));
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
        let destination = reader
            .index_graph(
                &mut worker,
                Endpoints {
                    start: &names[0],
                    end: &names[1],
                },
                &[],
                &shape,
                crate::kernels::schema::Destinations::Reachable,
            )
            .unwrap();
        for _ in 0_u8..2 {
            let mut actual = Vec::new();
            reachable_from(&mut worker, &destination, &[], 1_u64.into(), |word| {
                actual.push(u64::from(word));
            })
            .unwrap();
            assert_eq!(actual, expected);
        }
    }
}

#[test]
fn zero_width_projected_results_retain_their_row_count() {
    use ryo_table::{table::schema::Shape, table_write::interface::TableWriteServicePort as _};
    let shape = Shape::from(Vec::new());
    let mut writer = TestWriter::new(&shape);
    for _ in 0_i32..3_i32 {
        writer.append_row(
            0.into(),
            |_| panic!("zero-width row has no kinds"),
            |_| panic!("zero-width row has no cells"),
        );
    }
    assert_eq!(
        writer.finish().rows_as_words(),
        [Vec::<u64>::new(), Vec::new(), Vec::new()]
    );
}

#[test]
fn distinct_middle_keys_survive_a_full_partition_hash_collision() {
    use crate::kernels::concepts::traversal::service::reachable_from;
    use ryo_table::table::types::ColumnName;
    use std::hash::Hasher as _;

    #[cfg(target_pointer_width = "64")]
    let correction = 0_u64.wrapping_sub(0xf135_7aea_2e62_a9c5);
    #[cfg(target_pointer_width = "32")]
    let correction = u64::from(0_u32.wrapping_sub(0x93d7_65dd_u32.wrapping_pow(2)));
    let left = [0, 0, 0, 7, 19];
    let right = [0, 1, correction, 7, 19];
    let hash = |words: &[u64]| {
        let mut hasher = rustc_hash::FxHasher::default();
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
    let bound = reader
        .index_graph(
            &mut scratch,
            Endpoints {
                start: &start,
                end: &end,
            },
            &keys,
            &shape,
            crate::kernels::schema::Destinations::Reachable,
        )
        .unwrap();
    for (key, expected) in [(left, 2_u64), (right, 3_u64)] {
        let mut found = Vec::new();
        reachable_from(
            &mut scratch,
            &bound,
            &key.map(Into::into),
            1.into(),
            |word| found.push(u64::from(word)),
        )
        .unwrap();
        assert_eq!(found, [expected]);
    }
}

#[test]
fn empty_edge_table_traverses_and_indexes_once_per_column() {
    use super::schema::Destinations;
    use crate::kernels::concepts::traversal::service::reachable_from;
    use crate::test_tables::{PORTS, PortCall, Store};
    use ryo_table::{
        table::types::ColumnName, worker_tables::interface::WorkerTablesServicePort as _,
    };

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
    let address = std::sync::Arc::as_ptr(empty.as_ref()).addr();
    let mut scratch = GraphScratch::default();

    let _old = PORTS.replace(Some(Vec::new()));
    let mut writer = TestWriter::new(&output_shape);
    store
        .read(&empty)
        .index_graph(
            &mut scratch,
            Endpoints {
                start: &start,
                end: &end,
            },
            &keys,
            &shape,
            Destinations::Reachable,
        )
        .and_then(|columns| writer.write_graph(&mut scratch, &columns, Destinations::Reachable))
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
    let bound = reader
        .index_graph(
            &mut scratch,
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
    reachable_from(
        &mut scratch,
        &bound,
        &[1.into(), 1.into()],
        1.into(),
        |word| reached.push(u64::from(word)),
    )
    .expect("empty lookup succeeds");
    let index_calls = PORTS.take().expect("trace started");
    assert_eq!(reached, Vec::<u64>::new());
    assert!(!index_calls.contains(&PortCall::Cell(address)));
    assert_eq!(opened_columns(&index_calls), [0, 1, 2]);
}

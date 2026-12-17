//! Original edge-order, duplicate-rank and typed call dispatch observations.
use super::types::Walk;
use crate::cases::Recipe;
use crate::kernels::concepts::traversal_binding::types::OrderedLoan;
use crate::operator_catalog::collections::operators::interface::OperatorsItem as _;
use crate::operator_catalog::concepts::ordered_dfs_execution::interface::OrderedDfsExecutionServicePort as _;
use crate::operator_catalog::concepts::paired_columns::service_test as pairs;
use crate::operator_catalog::types::OrderedDfsArguments;
use crate::test_tables::{PORTS, PortCall, Store, TestTable, TestWriter};
use crate::{
    operator_catalog::errors::NoColumnNamedFault, operator_catalog::errors::OperatorFault,
    operator_catalog::types::OperatorName,
};
use instrumentation::Off;
use rustc_hash::FxHasher;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextLookup};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::hash::Hasher as _;
use std::sync::Arc;

const DFS: &str = "crates/ryo/crates/derived/src/domain/dfs/service_test.rs";
const WALK: &str = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/ordered_walk/item_test.rs";

/// Build a real table schema in the order the input columns were supplied.
fn schema(columns: &[(&str, CellKind)]) -> Shape {
    columns
        .iter()
        .map(|&(name, kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .collect::<Vec<_>>()
        .into()
}

/// Run the public column readers and compare only emitted rows or the upstream refusal.
fn walk(
    vertices: CellKind,
    roots: &[&[u64]],
    edges: &[&[u64]],
    requested_order: &str,
) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let roots_shape = schema(&[("root", vertices), ("partition", CellKind::Number)]);
    let edges_shape = schema(&[
        ("edge", CellKind::Number),
        ("rank", CellKind::Number),
        ("to", vertices),
        ("from", vertices),
        ("partition", CellKind::Number),
    ]);
    let args = OrderedDfsArguments {
        from: 0.into(),
        edges: 1.into(),
        root: "root".to_owned().into(),
        source: "from".to_owned().into(),
        destination: "to".to_owned().into(),
        order: requested_order.to_owned().into(),
        edge: "edge".to_owned().into(),
        keys: vec!["partition".to_owned().into()],
        output: "visit".to_owned().into(),
    };
    let mut writer =
        TestWriter::new(&super::factory::new(&args).shape(&[&roots_shape, &edges_shape])?);
    crate::test_kernels::open_ordered(
        &crate::operator_catalog::concepts::ordered_dfs_kernel::factory::new(Off),
        OrderedLoan::from((
            pairs::open(
                &crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off),
                &TestTable::from_rows(&roots_shape, roots).reader(),
                &TestTable::from_rows(&edges_shape, edges).reader(),
                [],
                &mut writer,
            ),
            &mut Walk::default(),
        )),
    )
    .run_ordered_dfs(&args, &roots_shape, &edges_shape)?;
    Ok(writer.finish().rows_as_words())
}

#[test]
fn domain_ordered_dfs_service_test_succeeds() {
    let rows = walk(
        CellKind::Number,
        &[&[1, 4], &[1, 4]],
        &[&[1, 6, 3, 1, 4], &[0, 5, 2, 1, 4], &[9, 1, 3, 1, 8]],
        "rank",
    )
    .expect("ordered edges");
    crate::cases::check(
        "crates/ryo/crates/operators/src/domain/ordered_dfs/service_test.rs",
        "an_ordered_walk_reads_its_edge_columns_in_order",
        &vec![vec![4, 1, 1, 2, 0, 0], vec![4, 1, 1, 3, 1, 1]],
        &rows,
    );
}

#[test]
fn refuses() {
    let duplicate = walk(
        CellKind::Number,
        &[&[1, 0]],
        &[&[0, 5, 2, 1, 0], &[1, 5, 3, 1, 0]],
        "rank",
    );
    crate::cases::check(
        DFS,
        "two_edges_with_one_key_and_one_order_are_refused",
        &Err(OperatorFault::DuplicateDfsOrder),
        &duplicate,
    );
    let absent = walk(CellKind::Number, &[&[1, 0]], &[&[0, 5, 2, 1, 0]], "missing");
    let expected = schema(&[
        ("edge", CellKind::Number),
        ("rank", CellKind::Number),
        ("to", CellKind::Number),
        ("from", CellKind::Number),
        ("partition", CellKind::Number),
    ]);
    crate::cases::check(
        DFS,
        "an_order_column_the_edges_lack_is_refused",
        &Err(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
            name: "missing".to_owned().into(),
            shape: expected,
        }))),
        &absent,
    );
}

#[test]
fn domain_physical_plan_collections_kernels_ordered_walk_item_test_succeeds() {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    crate::cases::check(
        WALK,
        "a_union_does_not_run_it",
        &Ok(false),
        &crate::test_dispatch::union_entered("operators.kernel.ordered-dfs"),
    );
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    let made = fixture_words.intern(&mut dict, b"made".as_slice().into());
    // The original Name was resolved through its bytes, independently of the made symbol.
    let name_bytes = [b"ma".as_slice(), b"de".as_slice()].concat();
    let TextLookup::Found(name) = fixture_words.find(&dict, name_bytes.as_slice().into()) else {
        panic!("missing canonical name")
    };
    let symbol = u64::from(u32::from(made));
    let from_name = u64::from(u32::from(name));
    let reserved = u64::from(u32::from(
        fixture_words.reserve(&mut dict, name_bytes.as_slice().into()),
    ));
    assert_ne!(reserved, from_name);
    let rows = walk(
        CellKind::Symbol,
        &[&[symbol, 0]],
        &[
            &[7, 0, from_name, from_name, 0],
            &[9, 0, reserved, reserved, 0],
        ],
        "rank",
    );
    crate::cases::check(
        WALK,
        "a_symbol_and_a_name_of_its_text_are_one_entity",
        &Ok(vec![vec![0, symbol, from_name, from_name, 7, 0]]),
        &rows,
    );
}

#[test]
fn domain_dfs_service_test_succeeds() {
    let paths = walk(
        CellKind::Number,
        &[&[4, 0]],
        &[&[1, 8, 5, 4, 0], &[2, 3, 6, 4, 0], &[3, 1, 7, 6, 0]],
        "rank",
    );
    crate::cases::check(
        DFS,
        "every_edge_has_the_run_of_edges_leaving_its_vertex",
        &Ok(vec![
            vec![0, 4, 4, 6, 2, 0],
            vec![0, 4, 6, 7, 3, 1],
            vec![0, 4, 4, 5, 1, 2],
        ]),
        &paths,
    );
}

#[test]
fn partition_hash_collision_preserves_both_edge_runs() {
    #[cfg(target_pointer_width = "64")]
    let correction = 0_u64.wrapping_sub(0xf135_7aea_2e62_a9c5);
    #[cfg(target_pointer_width = "32")]
    let correction = u64::from(0_u32.wrapping_sub(0x93d7_65dd_u32.wrapping_pow(2)));
    let hash = |partition, source| {
        let mut hash = FxHasher::default();
        hash.write_u64(partition);
        hash.write_u64(source);
        hash.finish()
    };
    assert_eq!(hash(0, 0), hash(1, correction));
    let actual = walk(
        CellKind::Number,
        &[&[0, 0], &[correction, 1]],
        &[&[4, 0, 3, 0, 0], &[8, 0, 9, correction, 1]],
        "rank",
    );
    assert_eq!(
        actual,
        Ok(vec![
            vec![0, 0, 0, 3, 4, 0],
            vec![1, correction, correction, 9, 8, 0]
        ])
    );
}

#[test]
fn absent_order_and_repeated_signed_order_have_different_faults() {
    let absent = walk(
        CellKind::Number,
        &[&[1, 0]],
        &[&[7, u64::MAX, 2, 1, 0]],
        "rank",
    )
    .unwrap_err();
    assert_eq!(absent, OperatorFault::MissingDfsOrder);
    assert_eq!(absent.to_string(), "ordered-dfs: an edge with no order");
    let negative = (-2_i64).cast_unsigned();
    let tied = walk(
        CellKind::Number,
        &[&[1, 0]],
        &[&[7, negative, 2, 1, 0], &[8, negative, 3, 1, 0]],
        "rank",
    )
    .unwrap_err();
    assert_eq!(tied, OperatorFault::DuplicateDfsOrder);
    assert_eq!(tied.to_string(), "duplicate ordered-dfs order");
}

#[test]
fn partitioned_walk_binds_columns_once_across_sort_visits_and_emission() {
    for key_count in [0_u32, 2, 6] {
        for edge_count in [0_u64, 1, 64] {
            let keys: Vec<_> = (0..key_count).map(|i| format!("key{i}").into()).collect();
            let make_shape = |names: &[&str]| -> Shape {
                names
                    .iter()
                    .map(|name| (*name).to_owned().into())
                    .chain(keys.iter().cloned())
                    .map(|name| ShapeColumn {
                        name,
                        kind: CellKind::Number,
                    })
                    .collect::<Vec<_>>()
                    .into()
            };
            let roots_shape = make_shape(&["root"]);
            let edges_shape = make_shape(&["to", "edge", "rank", "from"]);
            let args = OrderedDfsArguments {
                from: 0.into(),
                edges: 1.into(),
                root: "root".to_owned().into(),
                source: "from".to_owned().into(),
                destination: "to".to_owned().into(),
                order: "rank".to_owned().into(),
                edge: "edge".to_owned().into(),
                keys,
                output: "visit".to_owned().into(),
            };
            let partition = || (0..key_count).map(|number| u64::from(number) + 10);
            let root: Vec<_> = std::iter::once(0).chain(partition()).collect();
            let roots = TestTable::from_rows(&roots_shape, &[&root, &root]);
            let mut words = (0..edge_count)
                .rev()
                .map(|n| {
                    [n + 1, n + 100, 0, n]
                        .into_iter()
                        .chain(partition())
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            if key_count > 0 && edge_count > 0 {
                let mut foreign = words.last().expect("positive count").clone();
                *foreign.last_mut().expect("has final partition key") += 1;
                words.push(foreign);
            }
            let edges = TestTable::from_rows(
                &edges_shape,
                &words.iter().map(Vec::as_slice).collect::<Vec<_>>(),
            );
            let mut writer = TestWriter::new(
                &super::factory::new(&args)
                    .shape(&[&roots_shape, &edges_shape])
                    .expect("valid walk"),
            );
            let store = Store::<true>::default();
            let _old = PORTS.replace(Some(Vec::new()));
            crate::test_kernels::open_ordered(
                &crate::operator_catalog::concepts::ordered_dfs_kernel::factory::new(Off),
                OrderedLoan::from((
                    pairs::open(
                        &crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off),
                        &store.read(&roots),
                        &store.read(&edges),
                        [],
                        &mut writer,
                    ),
                    &mut Walk::default(),
                )),
            )
            .run_ordered_dfs(&args, &roots_shape, &edges_shape)
            .expect("ordered walk");
            let calls = PORTS.take().expect("trace started");
            let expected = (0..edge_count)
                .map(|n| {
                    partition()
                        .chain([0, n, n + 1, n + 100, n])
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            assert_eq!(writer.finish().rows_as_words(), expected);
            for (table, width) in [(&roots, 1 + key_count), (&edges, 4 + key_count)] {
                let address = Arc::as_ptr(table.as_ref()).addr();
                assert!(calls.contains(&PortCall::Read(address)));
                assert!(!calls.contains(&PortCall::Cell(address)));
                for column in 0..width {
                    assert_eq!(
                        calls
                            .iter()
                            .filter(|call| **call == PortCall::Column(address, column.into()))
                            .count(),
                        1
                    );
                }
            }
        }
    }
}

#[test]
fn aliased_walk_arguments_open_each_physical_column_once() {
    let roots_shape = schema(&[("from", CellKind::Number), ("unused", CellKind::Number)]);
    let edges_shape = schema(&[
        ("from", CellKind::Number),
        ("to", CellKind::Number),
        ("edge_id", CellKind::Number),
        ("unused", CellKind::Number),
    ]);
    let args = OrderedDfsArguments {
        from: 0.into(),
        edges: 1.into(),
        root: "from".to_owned().into(),
        source: "from".to_owned().into(),
        destination: "to".to_owned().into(),
        order: "edge_id".to_owned().into(),
        edge: "edge_id".to_owned().into(),
        keys: vec!["from".to_owned().into()],
        output: "visit".to_owned().into(),
    };
    let roots = TestTable::from_rows(&roots_shape, &[&[1, 99]]);
    let edges = TestTable::from_rows(&edges_shape, &[&[1, 3, 20, 99], &[1, 2, 10, 99]]);
    let mut writer = TestWriter::new(
        &super::factory::new(&args)
            .shape(&[&roots_shape, &edges_shape])
            .expect("valid aliased walk"),
    );
    let store = Store::<true>::default();
    let _old = PORTS.replace(Some(Vec::new()));
    crate::test_kernels::open_ordered(
        &crate::operator_catalog::concepts::ordered_dfs_kernel::factory::new(Off),
        OrderedLoan::from((
            pairs::open(
                &crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off),
                &store.read(&roots),
                &store.read(&edges),
                [],
                &mut writer,
            ),
            &mut Walk::default(),
        )),
    )
    .run_ordered_dfs(&args, &roots_shape, &edges_shape)
    .expect("aliased ordered walk succeeds");
    let calls = PORTS.take().expect("trace started");
    assert_eq!(
        writer.finish().rows_as_words(),
        vec![vec![1, 1, 1, 2, 10, 0], vec![1, 1, 1, 3, 20, 1]]
    );
    for (table, expected_columns) in [(&roots, &[0_u32][..]), (&edges, &[0_u32, 1, 2][..])] {
        let address = Arc::as_ptr(table.as_ref()).addr();
        assert!(calls.contains(&PortCall::Read(address)));
        assert!(!calls.contains(&PortCall::Cell(address)));
        let mut opened = calls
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
        opened.sort_unstable();
        assert_eq!(opened, expected_columns);
    }
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        operator_sample!(OrderedDfs, super::factory::new),
        OperatorName::OrderedDfs,
        &[0, 1],
        crate::cases::projected(&[
            ("key", CellKind::Number),
            ("node", CellKind::Node),
            ("parent", CellKind::Node),
            ("child", CellKind::Node),
            ("key", CellKind::Number),
            ("output", CellKind::Number),
        ]),
        Recipe::Read,
    );
}

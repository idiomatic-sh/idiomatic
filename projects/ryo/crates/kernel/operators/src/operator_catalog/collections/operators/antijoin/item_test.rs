//! Observe the operation through its real file-worker and store ports.
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort as _;

use crate::kernels::concepts::antijoin_kernel::interface::AntijoinKernelServicePort as _;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::operands::types::FileDomain;
use crate::operator_catalog::collections::operators::antijoin::types::AntijoinContext;
use ryo_table::{
    table::{
        schema::Shape,
        types::{CellKind, KeyReach, ShapeColumn},
    },
    table_write::interface::TableWriteServicePort as _,
    worker_tables::interface::WorkerTablesServicePort as _,
};
#[test]
fn physical_probe() -> Result<(), crate::OperatorFault> {
    let source = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/probe/item_test.rs";
    let anti = crate::OperatorCall::Antijoin(crate::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["0".to_owned().into()],
        right_on: vec!["0".to_owned().into()],
    });
    let shape = crate::test_dispatch::numeric_shape(1);
    let point = "operators.kernel.antijoin.probe";

    crate::cases::check(
        source,
        "an_antijoin_runs_it",
        &true,
        &(crate::test_dispatch::entered_kernel(
            &anti,
            &[(&shape, &[&[3], &[7]]), (&shape, &[&[7]])],
            &[&[3]],
            point,
        )?),
    );
    crate::cases::check(
        source,
        "a_union_does_not_run_it",
        &false,
        &(crate::test_dispatch::union_entered(point)?),
    );
    Ok(())
}

#[test]
fn physical_probe_right() -> Result<(), crate::OperatorFault> {
    let source = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/probe_right/item_test.rs";
    let anti = crate::OperatorCall::Antijoin(crate::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["0".to_owned().into()],
        right_on: vec!["0".to_owned().into()],
    });
    let shape = crate::test_dispatch::numeric_shape(1);
    let union = crate::OperatorCall::Union(crate::UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    for (label, call, expected, expected_index) in [
        ("an_antijoin_runs_it", anti, vec![vec![3]], true),
        (
            "a_union_does_not_run_it",
            union,
            vec![vec![3], vec![7]],
            false,
        ),
    ] {
        let left = crate::test_tables::TestTable::from_rows(&shape, &[&[3], &[7]]);
        let right = crate::test_tables::TestTable::from_rows(&shape, &[&[7]]);
        let mut work = crate::test_worker::restore(
            crate::builder::empty_tree(),
            ryo_symbols::factory::new(instrumentation::Off),
            &call,
            [
                crate::PlanInput::Relation(0.into()),
                crate::PlanInput::Relation(1.into()),
            ],
            &[shape.clone(), shape.clone()],
            vec![left.clone(), right.clone()],
            instrumentation::Off,
        )?;
        assert_eq!(crate::test_streams::output(&mut work, 0)?, expected);
        let cached = |table: &crate::test_tables::TestTable| {
            table
                .reader()
                .postings()
                .iter()
                .any(|slot| slot.get().is_some())
        };
        crate::cases::check(
            source,
            label,
            &(false, expected_index),
            &(cached(&left), cached(&right)),
        );
    }
    Ok(())
}

#[test]
fn composite_multi_key_skewed_first_column_is_exact_and_linear() -> Result<(), crate::OperatorFault>
{
    let shape = crate::test_dispatch::numeric_shape(3);
    let anti = crate::OperatorCall::Antijoin(crate::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec![
            "0".to_owned().into(),
            "1".to_owned().into(),
            "2".to_owned().into(),
        ],
        right_on: vec![
            "0".to_owned().into(),
            "1".to_owned().into(),
            "2".to_owned().into(),
        ],
    });
    // Left-indexed path (|L| < |R|) with duplicate left keys and all rows sharing col 0 = 1.
    let mut left_rows: Vec<[u64; 3]> = Vec::new();
    for i in 0_u64..1_000_u64 {
        left_rows.push([1_u64, i, i + 1_u64]);
        if i % 250_u64 == 0_u64 {
            left_rows.push([1_u64, i, i + 1_u64]);
        }
    }
    let mut right_rows: Vec<[u64; 3]> = Vec::new();
    for i in 0_u64..1_000_u64 {
        if i % 100_u64 != 0_u64 {
            right_rows.push([1_u64, i, i + 1_u64]);
        }
    }
    // Pad right with extra skewed entries so |R| > |L| decisively.
    for i in 1_000_u64..4_000_u64 {
        right_rows.push([1_u64, i, i + 1_u64]);
    }
    let left_refs: Vec<&[u64]> = left_rows.iter().map(<[u64; 3]>::as_slice).collect();
    let right_refs: Vec<&[u64]> = right_rows.iter().map(<[u64; 3]>::as_slice).collect();
    let left = crate::test_tables::TestTable::from_rows(&shape, &left_refs);
    let right = crate::test_tables::TestTable::from_rows(&shape, &right_refs);
    let mut work = crate::test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(instrumentation::Off),
        &anti,
        [
            crate::PlanInput::Relation(0.into()),
            crate::PlanInput::Relation(1.into()),
        ],
        &[shape.clone(), shape.clone()],
        vec![left, right],
        instrumentation::Off,
    )?;
    let expected_left_indexed: Vec<Vec<u64>> = left_rows
        .iter()
        .filter(|row| row[1] % 100_u64 == 0_u64)
        .map(|row| row.to_vec())
        .collect();
    assert_eq!(
        crate::test_streams::output(&mut work, 0)?,
        expected_left_indexed
    );

    // Right-indexed path (|R| <= |L|) with all rows sharing col 0 = 1.
    let small_right_rows: Vec<[u64; 3]> = (0_u64..500_u64)
        .map(|i| [1_u64, i * 2_u64, i * 2_u64 + 1_u64])
        .collect();
    let small_right_refs: Vec<&[u64]> = small_right_rows.iter().map(<[u64; 3]>::as_slice).collect();
    let left_big = crate::test_tables::TestTable::from_rows(&shape, &left_refs);
    let right_small = crate::test_tables::TestTable::from_rows(&shape, &small_right_refs);
    let mut work_small = crate::test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(instrumentation::Off),
        &anti,
        [
            crate::PlanInput::Relation(0.into()),
            crate::PlanInput::Relation(1.into()),
        ],
        &[shape.clone(), shape],
        vec![left_big, right_small],
        instrumentation::Off,
    )?;
    let expected_right_indexed: Vec<Vec<u64>> = left_rows
        .iter()
        .filter(|row| row[1] % 2_u64 == 1_u64)
        .map(|row| row.to_vec())
        .collect();
    assert_eq!(
        crate::test_streams::output(&mut work_small, 0)?,
        expected_right_indexed
    );
    Ok(())
}

#[test]
fn mismatched_cell_kind_key_pair_is_not_dropped_under_single_file_clean()
-> Result<(), crate::OperatorFault> {
    use ryo_table::{
        table::{
            schema::Shape,
            types::{CellKind, ShapeColumn},
        },
        table_write::interface::TableWriteServicePort as _,
        worker_tables::interface::WorkerTablesServicePort as _,
    };
    let left_shape = Shape::from(vec![
        ShapeColumn {
            name: "node".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "tag".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    let right_shape = Shape::from(vec![
        ShapeColumn {
            name: "node".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "tag".to_owned().into(),
            kind: CellKind::Symbol,
        },
    ]);
    let args = crate::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["node".to_owned().into(), "tag".to_owned().into()],
        right_on: vec!["node".to_owned().into(), "tag".to_owned().into()],
    };
    let left = crate::test_tables::TestTable::from_rows(&left_shape, &[&[1_u64, 10_u64]]);
    let right = crate::test_tables::TestTable::from_rows(&right_shape, &[&[1_u64, 20_u64]]);
    let mut store = crate::test_tables::Store::<false>::default();
    let prepared = store.prepare(&left_shape);
    let mut writer = store.write(&prepared, 1.into());
    crate::test_worker::kernels(
        ryo_symbols::factory::new(instrumentation::Off),
        instrumentation::Off,
    )
    .paired(&left.reader(), &right.reader(), [], &mut writer)
    .antijoin(
        &args,
        super::types::AntijoinShapes {
            left: &left_shape,
            right: &right_shape,
        },
        FileDomain::SingleFileClean.into(),
    )?;
    let out = writer.finish();
    assert_eq!(
        out.rows_as_words(),
        vec![vec![1_u64, 10_u64]],
        "mismatched CellKind pair must NOT be dropped as CellKind::File under SingleFileClean"
    );
    Ok(())
}

/// Wrapper around `TableRead` that counts every candidate row inspected inside `TableRead::find`.
struct ProbeCountingReader<'a, R> {
    /// Underlying right-hand table reader.
    inner: &'a R,
    /// Total candidate rows visited across all `find` callbacks.
    probes: &'a std::cell::Cell<usize>,
}

impl<R: ryo_table::stored_read::interface::StoredReadServicePort>
    ryo_table::stored_read::interface::StoredReadServicePort for ProbeCountingReader<'_, R>
{
    fn width(&self) -> ryo_table::table::types::Count {
        self.inner.width()
    }
    fn rows(&self) -> ryo_table::table::types::RowCount {
        self.inner.rows()
    }
    fn kind(&self, column: ryo_table::table::schema::ColumnNumber) -> CellKind {
        self.inner.kind(column)
    }
    fn cell(
        &self,
        row: ryo_table::table::types::RowNumber,
        column: ryo_table::table::schema::ColumnNumber,
    ) -> ryo_table::table::types::CellWord {
        self.inner.cell(row, column)
    }
}

impl<R: ryo_table::table_columns::interface::TableColumnsServicePort>
    ryo_table::table_columns::interface::TableColumnsServicePort for ProbeCountingReader<'_, R>
{
    type Cursor<'a>
        = R::Cursor<'a>
    where
        Self: 'a;
    fn column(&self, column: ryo_table::table::schema::ColumnNumber) -> Self::Cursor<'_> {
        self.inner.column(column)
    }
}

impl<R: ryo_table::table_read::interface::TableReadServicePort>
    ryo_table::table_read::interface::TableReadServicePort for ProbeCountingReader<'_, R>
{
    fn matching(
        &self,
        column: ryo_table::table::schema::ColumnNumber,
        key: ryo_table::table::types::CellWord,
        into: &mut Vec<ryo_table::table::types::RowNumber>,
    ) {
        self.inner.matching(column, key, into);
    }
    fn rows_of(
        &self,
        column: ryo_table::table::schema::ColumnNumber,
        key: ryo_table::table::types::CellWord,
    ) -> ryo_table::table::types::MatchedRows<'_> {
        self.inner.rows_of(column, key)
    }
    fn find(
        &self,
        column: ryo_table::table::schema::ColumnNumber,
        key: ryo_table::table::types::CellWord,
    ) -> impl Iterator<Item = ryo_table::table::types::RowNumber> + '_ {
        self.inner.find(column, key).inspect(|_| {
            self.probes.set(self.probes.get().saturating_add(1));
        })
    }
}

/// Proves skewed multi-key `Antijoin` (`col 0 = constant`, `N = 200` vs `4N = 800`) trips the
/// dynamic composite-hash fallback after O(1) postings visits instead of scanning O(N^2) entries.
#[test]
fn skewed_multikey_antijoin_probes_trigger_composite_fallback_n_vs_4n()
-> Result<(), crate::OperatorFault> {
    let schema = Shape::from(vec![
        ShapeColumn {
            name: "grp".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "item".to_owned().into(),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: "tag".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    let keys = vec![
        "grp".to_owned().into(),
        "item".to_owned().into(),
        "tag".to_owned().into(),
    ];
    let args = crate::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: keys.clone(),
        right_on: keys,
    };
    let run_count = |count: usize| -> Result<(usize, usize), crate::OperatorFault> {
        let left_rows: Vec<[u64; 3]> = (0..count)
            .map(|idx| {
                let num = u64::try_from(idx).unwrap();
                [7_u64, num, num * 3]
            })
            .collect();
        let right_rows: Vec<[u64; 3]> = (0..count)
            .map(|idx| {
                let num = u64::try_from(idx).unwrap();
                let item = if idx.is_multiple_of(2) {
                    num
                } else {
                    num + 10_000
                };
                [7_u64, item, num * 3]
            })
            .collect();
        let left = crate::test_tables::TestTable::from_rows(
            &schema,
            &left_rows
                .iter()
                .map(<[u64; 3]>::as_slice)
                .collect::<Vec<_>>(),
        );
        let right = crate::test_tables::TestTable::from_rows(
            &schema,
            &right_rows
                .iter()
                .map(<[u64; 3]>::as_slice)
                .collect::<Vec<_>>(),
        );
        let probes = std::cell::Cell::new(0_usize);
        let right_reader = right.reader();
        let counted_right = ProbeCountingReader {
            inner: &right_reader,
            probes: &probes,
        };
        let mut store = crate::test_tables::Store::<false>::default();
        let prepared = store.prepare(&schema);
        let mut writer = store.write(&prepared, count.into());
        crate::test_worker::kernels(
            ryo_symbols::factory::new(instrumentation::Off),
            instrumentation::Off,
        )
        .paired(&left.reader(), &counted_right, [], &mut writer)
        .antijoin(
            &args,
            super::types::AntijoinShapes {
                left: &schema,
                right: &schema,
            },
            FileDomain::General.into(),
        )?;
        let out = writer.finish();
        Ok((out.rows_as_words().len(), probes.get()))
    };
    let (small_rows, small_probes) = run_count(200)?;
    let (quad_rows, quad_probes) = run_count(800)?;
    assert_eq!(small_rows, 100, "exact unmatched row count at N=200");
    assert_eq!(quad_rows, 400, "exact unmatched row count at 4N=800");
    assert!(
        small_probes > 0 && small_probes <= 128 && quad_probes <= 128,
        "skewed multi-key Antijoin must switch to composite hash after bounded postings visits, got N=200: {small_probes}, 4N=800: {quad_probes}"
    );
    Ok(())
}

/// Minimal contiguous column cursor used to verify tiny-table linear scan fast paths and NULL parity.
#[derive(Clone, Copy)]
struct ContigCursor<'a>(&'a [ryo_table::table::types::CellWord]);

impl ryo_table::column_read::interface::ColumnReadServicePort for ContigCursor<'_> {
    fn at(&self, row: ryo_table::table::types::RowNumber) -> ryo_table::table::types::CellWord {
        self.0[usize::try_from(u32::from(row)).unwrap()]
    }
    fn direct_slice(&self) -> ryo_table::table::types::DirectSlice<'_> {
        ryo_table::table::types::DirectSlice::Contiguous(self.0)
    }
}

/// Contiguous in-memory table that panics if postings (`rows_of` / `find`) are invoked.
struct ZeroPostingsContigTable<'a> {
    kinds: &'a [CellKind],
    cols: &'a [&'a [ryo_table::table::types::CellWord]],
    rows: usize,
}

impl ryo_table::stored_read::interface::StoredReadServicePort for ZeroPostingsContigTable<'_> {
    fn width(&self) -> ryo_table::table::types::Count {
        self.cols.len().into()
    }
    fn rows(&self) -> ryo_table::table::types::RowCount {
        self.rows.into()
    }
    fn kind(&self, column: ryo_table::table::schema::ColumnNumber) -> CellKind {
        self.kinds[usize::try_from(u32::from(column)).unwrap()]
    }
    fn cell(
        &self,
        row: ryo_table::table::types::RowNumber,
        column: ryo_table::table::schema::ColumnNumber,
    ) -> ryo_table::table::types::CellWord {
        self.cols[usize::try_from(u32::from(column)).unwrap()]
            [usize::try_from(u32::from(row)).unwrap()]
    }
}

impl ryo_table::table_columns::interface::TableColumnsServicePort for ZeroPostingsContigTable<'_> {
    type Cursor<'a>
        = ContigCursor<'a>
    where
        Self: 'a;
    fn column(&self, column: ryo_table::table::schema::ColumnNumber) -> Self::Cursor<'_> {
        ContigCursor(self.cols[usize::try_from(u32::from(column)).unwrap()])
    }
}

impl ryo_table::table_read::interface::TableReadServicePort for ZeroPostingsContigTable<'_> {
    fn matching(
        &self,
        _column: ryo_table::table::schema::ColumnNumber,
        _key: ryo_table::table::types::CellWord,
        _into: &mut Vec<ryo_table::table::types::RowNumber>,
    ) {
        panic!("tiny contiguous table must bypass matching postings build");
    }
    fn rows_of(
        &self,
        _column: ryo_table::table::schema::ColumnNumber,
        _value: ryo_table::table::types::CellWord,
    ) -> ryo_table::table::types::MatchedRows<'_> {
        panic!("tiny contiguous table must bypass rows_of postings build");
    }
    fn find(
        &self,
        _column: ryo_table::table::schema::ColumnNumber,
        _value: ryo_table::table::types::CellWord,
    ) -> impl Iterator<Item = ryo_table::table::types::RowNumber> + '_ {
        forbidden_postings("tiny contiguous table must bypass find postings build")
    }
}

#[test]
fn tiny_contiguous_antijoin_and_select_pair_null_semantics_bypass_postings()
-> Result<(), crate::OperatorFault> {
    use crate::operands::types::ProbeMark;
    use crate::operator_catalog::collections::operators::select::types::Candidates;
    use crate::operator_catalog::concepts::select_execution::service::{
        next_candidate, open_candidates,
    };
    use ryo_table::{
        table::{
            schema::Shape,
            types::{CellKind, CellWord, RowHit, ShapeColumn},
        },
        table_write::interface::TableWriteServicePort as _,
        worker_tables::interface::WorkerTablesServicePort as _,
    };

    let shape = Shape::from(vec![ShapeColumn {
        name: "k".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let left_col: &[CellWord] = &[
        CellWord::from(1_u64),
        CellWord::from(2_u64),
        CellWord::from(u64::MAX),
    ];
    let right_col: &[CellWord] = &[CellWord::from(2_u64), CellWord::from(u64::MAX)];
    let left = ZeroPostingsContigTable {
        kinds: &[CellKind::Node],
        cols: &[left_col],
        rows: 3,
    };
    let right = ZeroPostingsContigTable {
        kinds: &[CellKind::Node],
        cols: &[right_col],
        rows: 2,
    };

    // Antijoin: raw CellWord equality (u64::MAX == u64::MAX IS matched & excluded!).
    let args = crate::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["k".to_owned().into()],
        right_on: vec!["k".to_owned().into()],
    };
    let mut store = crate::test_tables::Store::<false>::default();
    let prepared = store.prepare(&shape);
    let mut writer = store.write(&prepared, 3.into());
    crate::test_worker::kernels(
        ryo_symbols::factory::new(instrumentation::Off),
        instrumentation::Off,
    )
    .paired(&left, &right, [], &mut writer)
    .antijoin(
        &args,
        super::types::AntijoinShapes {
            left: &shape,
            right: &shape,
        },
        FileDomain::General.into(),
    )?;
    assert_eq!(writer.finish().rows_as_words(), vec![vec![1_u64]]);

    // Select equijoin LinearPair: u64::MAX == u64::MAX is FALSE (must NOT match!).
    let inputs = [left, right];
    let mut scan = open_candidates(
        &Candidates::Pair {
            left: 0.into(),
            right: 0.into(),
        },
        &ProbeMark::Unmarked,
        &inputs,
    )?;
    let mut pairs = Vec::new();
    while let Some(pair) = next_candidate(&mut scan, RowHit::Miss)? {
        assert!(pair.len() > 1);
        pairs.push((u32::from(pair[0]), u32::from(pair[1])));
    }
    assert_eq!(pairs, vec![(1, 0)]);
    Ok(())
}

/// Raw-word cursor used to test large asymmetric antijoin scans without local `Vec<CellWord>`.
#[derive(Clone, Copy)]
struct RawWordCursor<'a>(&'a [u64]);

impl ryo_table::column_read::interface::ColumnReadServicePort for RawWordCursor<'_> {
    fn at(&self, row: ryo_table::table::types::RowNumber) -> ryo_table::table::types::CellWord {
        ryo_table::table::types::CellWord::from(self.0[usize::try_from(u32::from(row)).unwrap()])
    }
    fn direct_slice(&self) -> ryo_table::table::types::DirectSlice<'_> {
        ryo_table::table::types::DirectSlice::Translated
    }
}

/// Raw-word table that panics if postings (`rows_of` / `find` / `matching`) are invoked.
struct ZeroPostingsRawTable<'a> {
    kinds: &'a [CellKind],
    cols: &'a [&'a [u64]],
    rows: usize,
}

impl ryo_table::stored_read::interface::StoredReadServicePort for ZeroPostingsRawTable<'_> {
    fn width(&self) -> ryo_table::table::types::Count {
        self.cols.len().into()
    }
    fn rows(&self) -> ryo_table::table::types::RowCount {
        self.rows.into()
    }
    fn kind(&self, column: ryo_table::table::schema::ColumnNumber) -> CellKind {
        self.kinds[usize::try_from(u32::from(column)).unwrap()]
    }
    fn cell(
        &self,
        row: ryo_table::table::types::RowNumber,
        column: ryo_table::table::schema::ColumnNumber,
    ) -> ryo_table::table::types::CellWord {
        ryo_table::table::types::CellWord::from(
            self.cols[usize::try_from(u32::from(column)).unwrap()]
                [usize::try_from(u32::from(row)).unwrap()],
        )
    }
}

impl ryo_table::table_columns::interface::TableColumnsServicePort for ZeroPostingsRawTable<'_> {
    type Cursor<'a>
        = RawWordCursor<'a>
    where
        Self: 'a;
    fn column(&self, column: ryo_table::table::schema::ColumnNumber) -> Self::Cursor<'_> {
        RawWordCursor(self.cols[usize::try_from(u32::from(column)).unwrap()])
    }
}

impl ryo_table::table_read::interface::TableReadServicePort for ZeroPostingsRawTable<'_> {
    fn matching(
        &self,
        _column: ryo_table::table::schema::ColumnNumber,
        _key: ryo_table::table::types::CellWord,
        _into: &mut Vec<ryo_table::table::types::RowNumber>,
    ) {
        panic!("asymmetric EveryPiece antijoin must bypass matching postings build");
    }
    fn rows_of(
        &self,
        _column: ryo_table::table::schema::ColumnNumber,
        _value: ryo_table::table::types::CellWord,
    ) -> ryo_table::table::types::MatchedRows<'_> {
        panic!("asymmetric EveryPiece antijoin must bypass rows_of postings build");
    }
    fn find(
        &self,
        _column: ryo_table::table::schema::ColumnNumber,
        _value: ryo_table::table::types::CellWord,
    ) -> impl Iterator<Item = ryo_table::table::types::RowNumber> + '_ {
        forbidden_postings("asymmetric EveryPiece antijoin must bypass find postings build")
    }
}

#[test]
fn cross_file_asymmetric_everypiece_antijoin_scans_right_without_postings_and_matches_null()
-> Result<(), crate::OperatorFault> {
    let shape = Shape::from(vec![
        ShapeColumn {
            name: "k".to_owned().into(),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: "tag".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    let left_k = [10_u64, u64::MAX, 20, 30, 10, 40];
    let left_tag = [0_u64, 1, 2, 3, 4, 5];
    let mut right_k = vec![9_999_u64; 5_000];
    let right_tag = vec![0_u64; 5_000];
    right_k[500] = 20_u64;
    right_k[2_500] = u64::MAX;

    let left = ZeroPostingsRawTable {
        kinds: &[CellKind::Symbol, CellKind::Number],
        cols: &[&left_k, &left_tag],
        rows: left_k.len(),
    };
    let right = ZeroPostingsRawTable {
        kinds: &[CellKind::Symbol, CellKind::Number],
        cols: &[&right_k, &right_tag],
        rows: right_k.len(),
    };
    let args = crate::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["k".to_owned().into()],
        right_on: vec!["k".to_owned().into()],
    };
    let mut store = crate::test_tables::Store::<false>::default();
    let prepared = store.prepare(&shape);
    let mut writer = store.write(&prepared, 6.into());
    crate::test_worker::kernels(
        ryo_symbols::factory::new(instrumentation::Off),
        instrumentation::Off,
    )
    .paired(&left, &right, [], &mut writer)
    .antijoin(
        &args,
        super::types::AntijoinShapes {
            left: &shape,
            right: &shape,
        },
        AntijoinContext {
            file_domain: FileDomain::General,
            phase: PairPhase::CrossFile,
            right_reaches: &[KeyReach::EveryPiece],
        },
    )?;
    assert_eq!(
        writer.finish().rows_as_words(),
        vec![vec![10, 0], vec![30, 3], vec![10, 4], vec![40, 5]]
    );

    let mut right_all = vec![9_999_u64; 5_000];
    right_all[0] = 10_u64;
    right_all[1] = u64::MAX;
    right_all[2] = 20_u64;
    right_all[3] = 30_u64;
    right_all[4] = 40_u64;
    let right_early = ZeroPostingsRawTable {
        kinds: &[CellKind::Symbol, CellKind::Number],
        cols: &[&right_all, &right_tag],
        rows: right_all.len(),
    };
    let mut early_writer = store.write(&prepared, 6.into());
    crate::test_worker::kernels(
        ryo_symbols::factory::new(instrumentation::Off),
        instrumentation::Off,
    )
    .paired(&left, &right_early, [], &mut early_writer)
    .antijoin(
        &args,
        super::types::AntijoinShapes {
            left: &shape,
            right: &shape,
        },
        AntijoinContext {
            file_domain: FileDomain::General,
            phase: PairPhase::CrossFile,
            right_reaches: &[KeyReach::EveryPiece],
        },
    )?;
    assert_eq!(
        early_writer.finish().rows_as_words(),
        Vec::<Vec<u64>>::new()
    );
    Ok(())
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        crate::cases::sample!(Antijoin, super::factory::new),
        crate::OperatorName::Antijoin,
        &[0, 1],
        crate::test_operations::schema(),
        crate::cases::Recipe::Read,
    );
}

/// Fail at cursor creation even when a caller never advances the cursor.
fn forbidden_postings(reason: &str) -> std::iter::Empty<ryo_table::table::types::RowNumber> {
    panic!("{reason}")
}

#[test]
fn cross_file_translated_scan_skips_postings_on_both_sides_of_the_tiny_buffer_limit()
-> Result<(), crate::OperatorFault> {
    let shape = Shape::from(vec![ShapeColumn {
        name: "k".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let args = crate::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["k".to_owned().into()],
        right_on: vec!["k".to_owned().into()],
    };
    let left = ZeroPostingsRawTable {
        kinds: &[CellKind::Symbol],
        cols: &[&[7, 9, u64::MAX, 3, 9, 8, 7]],
        rows: 7,
    };
    let mut store = crate::test_tables::Store::<false>::default();
    let prepared = store.prepare(&shape);
    let worker = crate::test_worker::kernels(
        ryo_symbols::factory::new(instrumentation::Off),
        instrumentation::Off,
    );
    for (rows, expected) in [(4_usize, vec![9, 9, 8]), (5, vec![9, 9])] {
        let right = ZeroPostingsRawTable {
            kinds: &[CellKind::Symbol],
            cols: &[&[7, 3, u64::MAX, 7, 8]],
            rows,
        };
        let mut writer = store.write(&prepared, 7.into());
        worker.paired(&left, &right, [], &mut writer).antijoin(
            &args,
            super::types::AntijoinShapes {
                left: &shape,
                right: &shape,
            },
            AntijoinContext {
                file_domain: FileDomain::General,
                phase: PairPhase::CrossFile,
                right_reaches: &[KeyReach::EveryPiece],
            },
        )?;
        assert_eq!(
            writer.finish().rows_as_words(),
            expected
                .into_iter()
                .map(|key| vec![key])
                .collect::<Vec<_>>()
        );
    }
    Ok(())
}

#[test]
fn local_antijoin_context_inherits_the_clean_file_guarantee_only_from_its_domain() {
    for (domain, phase) in [
        (FileDomain::General, PairPhase::SingleFile),
        (FileDomain::SingleFileClean, PairPhase::SingleFileClean),
    ] {
        let context = AntijoinContext::from(domain);
        assert_eq!(context.file_domain, domain);
        assert_eq!(context.phase, phase);
        assert_eq!(context.right_reaches, &[]);
    }
}

//! Observe the operation through its real file-worker and store ports.
use super::types::{AntijoinKey, AntijoinShapes, KeyHash};
use crate::cases::Recipe;
use crate::kernels::concepts::antijoin_kernel::interface::AntijoinKernelServicePort as _;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::kernels::concepts::composite_probe::interface::CompositeProbeServicePort as _;
use crate::kernels::concepts::composite_probe::types::CompositeProbeReader;
use crate::kernels::concepts::composite_probe_binding::interface::CompositeProbeBindingServicePort;
use crate::operands::types::{FileDomain, ProbeMark};
use crate::operator_catalog::collections::operators::antijoin::types::AntijoinContext;
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::concepts::candidate_cursor::interface::CandidateRowsServicePort as _;
use crate::operator_catalog::concepts::candidate_cursor::schema::{CandidatePlan, CandidateStep};
use crate::operator_catalog::concepts::candidate_cursor::service_test as cursor_tests;
use crate::operator_catalog::concepts::paired_columns::service_test as pairs;
use crate::test_tables::{Store, TestTable};
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::AntijoinArguments,
    operator_catalog::types::OperatorCall, operator_catalog::types::OperatorName,
    operator_catalog::types::UnionArguments, prepare::types::PlanInput,
};
use instrumentation::Off;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, Count, DirectSlice, KeyReach, MatchedRows, RowCount, RowHit, RowNumber,
    ShapeColumn,
};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_read::interface::TableReadServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::cell::Cell;
use std::iter::Empty;

#[test]
fn physical_probe() -> Result<(), OperatorFault> {
    let source = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/probe/item_test.rs";
    let anti = OperatorCall::Antijoin(AntijoinArguments {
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
fn physical_probe_right() -> Result<(), OperatorFault> {
    let source = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/probe_right/item_test.rs";
    let anti = OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["0".to_owned().into()],
        right_on: vec!["0".to_owned().into()],
    });
    let shape = crate::test_dispatch::numeric_shape(1);
    let union = OperatorCall::Union(UnionArguments {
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
        let left = TestTable::from_rows(&shape, &[&[3], &[7]]);
        let right = TestTable::from_rows(&shape, &[&[7]]);
        let mut work = crate::test_worker::restore(
            crate::run_factory::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            &call,
            [PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
            &[shape.clone(), shape.clone()],
            vec![left.clone(), right.clone()],
            Off,
        )?;
        assert_eq!(crate::test_streams::output(&mut work, 0)?, expected);
        let cached = |table: &TestTable| {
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
fn composite_multi_key_skewed_first_column_is_exact_and_linear() -> Result<(), OperatorFault> {
    let shape = crate::test_dispatch::numeric_shape(3);
    let anti = OperatorCall::Antijoin(AntijoinArguments {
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
    let left = TestTable::from_rows(&shape, &left_refs);
    let right = TestTable::from_rows(&shape, &right_refs);
    let mut work = crate::test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &anti,
        [PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
        &[shape.clone(), shape.clone()],
        vec![left, right],
        Off,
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
    let left_big = TestTable::from_rows(&shape, &left_refs);
    let right_small = TestTable::from_rows(&shape, &small_right_refs);
    let mut work_small = crate::test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &anti,
        [PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
        &[shape.clone(), shape],
        vec![left_big, right_small],
        Off,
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
-> Result<(), OperatorFault> {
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
    let args = AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["node".to_owned().into(), "tag".to_owned().into()],
        right_on: vec!["node".to_owned().into(), "tag".to_owned().into()],
    };
    let left = TestTable::from_rows(&left_shape, &[&[1_u64, 10_u64]]);
    let right = TestTable::from_rows(&right_shape, &[&[1_u64, 20_u64]]);
    let mut store = Store::<false>::default();
    let prepared = store.prepare(&left_shape);
    let mut writer = store.write(&prepared, 1.into());
    pairs::open(
        &crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off),
        &left.reader(),
        &right.reader(),
        [],
        &mut writer,
    )
    .antijoin(
        &args,
        AntijoinShapes {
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
    probes: &'a Cell<usize>,
}

impl<R: StoredReadServicePort> StoredReadServicePort for ProbeCountingReader<'_, R> {
    fn width(&self) -> Count {
        self.inner.width()
    }
    fn rows(&self) -> RowCount {
        self.inner.rows()
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        self.inner.kind(column)
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.inner.cell(row, column)
    }
}

impl<R: TableColumnsServicePort> TableColumnsServicePort for ProbeCountingReader<'_, R> {
    type Cursor<'a>
        = R::Cursor<'a>
    where
        Self: 'a;
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        self.inner.column(column)
    }
}

impl<R: TableReadServicePort> TableReadServicePort for ProbeCountingReader<'_, R> {
    fn matching(
        &self,
        column: ColumnNumber,
        key: CellWord,
        into: &mut ryo_table::table::types::RowBuffer,
    ) {
        self.inner.matching(column, key, into);
    }
    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_> {
        self.inner.rows_of(column, key)
    }
    fn find(&self, column: ColumnNumber, key: CellWord) -> impl Iterator<Item = RowNumber> + '_ {
        self.inner.find(column, key).inspect(|_| {
            self.probes.set(self.probes.get().saturating_add(1));
        })
    }
}

/// Proves skewed multi-key `Antijoin` (`col 0 = constant`, `N = 200` vs `4N = 800`) trips the
/// dynamic composite-hash fallback after O(1) postings visits instead of scanning O(N^2) entries.
#[test]
fn skewed_multikey_antijoin_probes_trigger_composite_fallback_n_vs_4n() -> Result<(), OperatorFault>
{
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
    let args = AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: keys.clone(),
        right_on: keys,
    };
    let run_count = |count: usize| -> Result<(usize, usize), OperatorFault> {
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
        let left = TestTable::from_rows(
            &schema,
            &left_rows
                .iter()
                .map(<[u64; 3]>::as_slice)
                .collect::<Vec<_>>(),
        );
        let right = TestTable::from_rows(
            &schema,
            &right_rows
                .iter()
                .map(<[u64; 3]>::as_slice)
                .collect::<Vec<_>>(),
        );
        let probes = Cell::new(0_usize);
        let right_reader = right.reader();
        let counted_right = ProbeCountingReader {
            inner: &right_reader,
            probes: &probes,
        };
        let mut store = Store::<false>::default();
        let prepared = store.prepare(&schema);
        let mut writer = store.write(&prepared, count.into());
        pairs::open(
            &crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off),
            &left.reader(),
            &counted_right,
            [],
            &mut writer,
        )
        .antijoin(
            &args,
            AntijoinShapes {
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
struct ContigCursor<'a>(&'a [CellWord]);

impl ColumnReadServicePort for ContigCursor<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        self.0[usize::try_from(u32::from(row)).unwrap()]
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Contiguous(self.0)
    }
}

/// Contiguous in-memory table that panics if postings (`rows_of` / `find`) are invoked.
struct ZeroPostingsContigTable<'a> {
    kinds: &'a [CellKind],
    cols: &'a [&'a [CellWord]],
    rows: usize,
}

impl StoredReadServicePort for ZeroPostingsContigTable<'_> {
    fn width(&self) -> Count {
        self.cols.len().into()
    }
    fn rows(&self) -> RowCount {
        self.rows.into()
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        self.kinds[usize::try_from(u32::from(column)).unwrap()]
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        self.cols[usize::try_from(u32::from(column)).unwrap()]
            [usize::try_from(u32::from(row)).unwrap()]
    }
}

impl TableColumnsServicePort for ZeroPostingsContigTable<'_> {
    type Cursor<'a>
        = ContigCursor<'a>
    where
        Self: 'a;
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        ContigCursor(self.cols[usize::try_from(u32::from(column)).unwrap()])
    }
}

impl TableReadServicePort for ZeroPostingsContigTable<'_> {
    fn matching(
        &self,
        _column: ColumnNumber,
        _key: CellWord,
        _into: &mut ryo_table::table::types::RowBuffer,
    ) {
        panic!("tiny contiguous table must bypass matching postings build");
    }
    fn rows_of(&self, _column: ColumnNumber, _value: CellWord) -> MatchedRows<'_> {
        panic!("tiny contiguous table must bypass rows_of postings build");
    }
    fn find(
        &self,
        _column: ColumnNumber,
        _value: CellWord,
    ) -> impl Iterator<Item = RowNumber> + '_ {
        forbidden_postings("tiny contiguous table must bypass find postings build")
    }
}

#[test]
fn tiny_contiguous_antijoin_and_select_pair_null_semantics_bypass_postings()
-> Result<(), OperatorFault> {
    let cursors = crate::operator_catalog::concepts::candidate_cursor::factory::new(Off);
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
    let args = AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["k".to_owned().into()],
        right_on: vec!["k".to_owned().into()],
    };
    let mut store = Store::<false>::default();
    let prepared = store.prepare(&shape);
    let mut writer = store.write(&prepared, 3.into());
    pairs::open(
        &crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off),
        &left,
        &right,
        [],
        &mut writer,
    )
    .antijoin(
        &args,
        AntijoinShapes {
            left: &shape,
            right: &shape,
        },
        FileDomain::General.into(),
    )?;
    assert_eq!(writer.finish().rows_as_words(), vec![vec![1_u64]]);

    // Select equijoin LinearPair: u64::MAX == u64::MAX is FALSE (must NOT match!).
    let inputs = [left, right];
    let predicate = Candidates::Pair {
        left: 0.into(),
        right: 0.into(),
    };
    let mut scan = cursor_tests::open_cursor(
        &cursors,
        &inputs,
        CandidatePlan {
            candidates: &predicate,
            probe: &ProbeMark::Unmarked,
            reaches: [KeyReach::EveryPiece; 2],
            phase: PairPhase::SingleFile,
        },
    )?;
    let mut pairs = Vec::new();
    while let CandidateStep::Tuple(pair) = scan.next_candidate(RowHit::Miss) {
        assert!(pair.len() > 1);
        pairs.push((u32::from(pair[0]), u32::from(pair[1])));
    }
    assert_eq!(pairs, vec![(1, 0)]);
    Ok(())
}

/// Raw-word cursor used to test large asymmetric antijoin scans without local `Vec<CellWord>`.
#[derive(Clone, Copy)]
struct RawWordCursor<'a>(&'a [u64]);

impl ColumnReadServicePort for RawWordCursor<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        CellWord::from(self.0[usize::try_from(u32::from(row)).unwrap()])
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
    }
}

/// Raw-word table that panics if postings (`rows_of` / `find` / `matching`) are invoked.
struct ZeroPostingsRawTable<'a> {
    kinds: &'a [CellKind],
    cols: &'a [&'a [u64]],
    rows: usize,
}

impl StoredReadServicePort for ZeroPostingsRawTable<'_> {
    fn width(&self) -> Count {
        self.cols.len().into()
    }
    fn rows(&self) -> RowCount {
        self.rows.into()
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        self.kinds[usize::try_from(u32::from(column)).unwrap()]
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        CellWord::from(
            self.cols[usize::try_from(u32::from(column)).unwrap()]
                [usize::try_from(u32::from(row)).unwrap()],
        )
    }
}

impl TableColumnsServicePort for ZeroPostingsRawTable<'_> {
    type Cursor<'a>
        = RawWordCursor<'a>
    where
        Self: 'a;
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        RawWordCursor(self.cols[usize::try_from(u32::from(column)).unwrap()])
    }
}

impl TableReadServicePort for ZeroPostingsRawTable<'_> {
    fn matching(
        &self,
        _column: ColumnNumber,
        _key: CellWord,
        _into: &mut ryo_table::table::types::RowBuffer,
    ) {
        panic!("asymmetric EveryPiece antijoin must bypass matching postings build");
    }
    fn rows_of(&self, _column: ColumnNumber, _value: CellWord) -> MatchedRows<'_> {
        panic!("asymmetric EveryPiece antijoin must bypass rows_of postings build");
    }
    fn find(
        &self,
        _column: ColumnNumber,
        _value: CellWord,
    ) -> impl Iterator<Item = RowNumber> + '_ {
        forbidden_postings("asymmetric EveryPiece antijoin must bypass find postings build")
    }
}

#[test]
fn cross_file_asymmetric_everypiece_antijoin_scans_right_without_postings_and_matches_null()
-> Result<(), OperatorFault> {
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
    let args = AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["k".to_owned().into()],
        right_on: vec!["k".to_owned().into()],
    };
    let mut store = Store::<false>::default();
    let prepared = store.prepare(&shape);
    let mut writer = store.write(&prepared, 6.into());
    pairs::open(
        &crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off),
        &left,
        &right,
        [],
        &mut writer,
    )
    .antijoin(
        &args,
        AntijoinShapes {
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
    pairs::open(
        &crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off),
        &left,
        &right_early,
        [],
        &mut early_writer,
    )
    .antijoin(
        &args,
        AntijoinShapes {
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
        operator_sample!(Antijoin, super::factory::new),
        OperatorName::Antijoin,
        &[0, 1],
        crate::test_operations::schema(),
        Recipe::Read,
    );
}

/// Fail at cursor creation even when a caller never advances the cursor.
fn forbidden_postings(reason: &str) -> Empty<RowNumber> {
    panic!("{reason}")
}

#[test]
fn cross_file_translated_scan_skips_postings_on_both_sides_of_the_tiny_buffer_limit()
-> Result<(), OperatorFault> {
    let shape = Shape::from(vec![ShapeColumn {
        name: "k".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let args = AntijoinArguments {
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
    let mut store = Store::<false>::default();
    let prepared = store.prepare(&shape);
    let worker = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    for (rows, expected) in [(4_usize, vec![9, 9, 8]), (5, vec![9, 9])] {
        let right = ZeroPostingsRawTable {
            kinds: &[CellKind::Symbol],
            cols: &[&[7, 3, u64::MAX, 7, 8]],
            rows,
        };
        let mut writer = store.write(&prepared, 7.into());
        pairs::open(&worker, &left, &right, [], &mut writer).antijoin(
            &args,
            AntijoinShapes {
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

#[test]
fn both_composite_indexes_preserve_the_prefix_and_colliding_suffix() -> Result<(), OperatorFault> {
    #[cfg(target_pointer_width = "64")]
    let correction = 0_u64.wrapping_sub(0xf135_7aea_2e62_a9c5);
    #[cfg(target_pointer_width = "32")]
    let correction = u64::from(0_u32.wrapping_sub(0x93d7_65dd_u32.wrapping_pow(2)));
    let shape = crate::test_dispatch::numeric_shape(4);
    let names = ["0", "1", "2"].map(|name| name.to_owned().into());
    let args = AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: names.to_vec(),
        right_on: names.to_vec(),
    };
    let right = TestTable::from_rows(&shape, &[[0_u64; 4].as_slice(); 80]);
    let worker = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let mut store = Store::<false>::default();
    let prepared = store.prepare(&shape);
    // The first three rows miss in postings. The fourth exceeds the 64-row skew
    // threshold. Vary the suffix size to force each direction of the hash join.
    for count in [48_u64, 112] {
        let rows: Vec<[u64; 4]> = (0..count)
            .map(|id| {
                if id < 3 {
                    [1, 0, 0, id]
                } else if id % 2 == 1 {
                    [0, 1, correction, id]
                } else {
                    [0, 0, 0, id]
                }
            })
            .collect();
        let left = TestTable::from_rows(
            &shape,
            &rows.iter().map(<[u64; 4]>::as_slice).collect::<Vec<_>>(),
        );
        let reader = left.reader();
        let fields = [0_u32, 1, 2].map(|idx| reader.column(idx.into()));
        let first = AntijoinKey(&fields, 3.into());
        let second = AntijoinKey(&fields, 4.into());
        assert_eq!(
            compare(
                &CompositeProbeReader::default(),
                fields.as_slice(),
                first.1,
                second.1
            ),
            RowHit::Miss
        );
        assert_eq!(KeyHash::from(first).0, KeyHash::from(second).0);
        let mut writer = store.write(&prepared, rows.len().into());
        pairs::open(&worker, &reader, &right.reader(), [], &mut writer).antijoin(
            &args,
            AntijoinShapes {
                left: &shape,
                right: &shape,
            },
            FileDomain::General.into(),
        )?;
        let expected: Vec<_> = rows
            .iter()
            .filter(|row| row[3] < 3 || row[3] % 2 == 1)
            .map(|row| row.to_vec())
            .collect();
        assert_eq!(writer.finish().rows_as_words(), expected);
    }
    Ok(())
}

/// Reject one null word. Deliberately accept unequal non-null words so the tests
/// detect a reader delegating raw equality to the policy.
#[derive(Clone, Copy)]
struct DistinctNulls(CellWord);

impl CompositeProbeBindingServicePort for DistinctNulls {
    type Reader<'a, L, R>
        = CompositeProbeReader<(&'a Self, &'a [L], &'a [R])>
    where
        L: ColumnReadServicePort + 'a,
        R: ColumnReadServicePort + 'a;
    fn word_match(&self, left: CellWord, right: CellWord) -> RowHit {
        if left == self.0 || right == self.0 {
            RowHit::Miss
        } else {
            RowHit::Hit
        }
    }
}
#[test]
fn selected_reader_controls_composite_matches_and_skew_fallback() -> Result<(), OperatorFault> {
    let shape = crate::test_dispatch::numeric_shape(2);
    let args = AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["0".to_owned().into(), "1".to_owned().into()],
        right_on: vec!["0".to_owned().into(), "1".to_owned().into()],
    };
    let matcher = crate::operator_catalog::concepts::ordered_match_groups::factory::new(
        Off,
        crate::operator_catalog::concepts::ordered_match_keys::factory::new(Off),
    );
    let groups = crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default());
    let exact = crate::operator_catalog::concepts::paired_columns::factory::new(
        Off,
        &matcher,
        groups.clone(),
        CompositeProbeReader::default(),
    );
    let distinct = crate::operator_catalog::concepts::paired_columns::factory::new(
        Off,
        &matcher,
        groups,
        DistinctNulls(u64::MAX.into()),
    );
    let mut store = Store::<false>::default();
    let prepared = store.prepare(&shape);
    // Tiny scan, postings, then the two possible index directions on a skewed bucket.
    for (left_count, right_count) in [(1, 1), (5, 16), (32, 80), (96, 80)] {
        for key in [[7, u64::MAX], [u64::MAX, 7]] {
            let left = TestTable::from_rows(&shape, &vec![key.as_slice(); left_count]);
            let right = TestTable::from_rows(&shape, &vec![key.as_slice(); right_count]);
            let context = AntijoinContext {
                file_domain: FileDomain::General,
                phase: PairPhase::CrossFile,
                right_reaches: &[],
            };
            let shapes = AntijoinShapes {
                left: &shape,
                right: &shape,
            };
            let mut native = store.write(&prepared, left_count.into());
            pairs::open(&exact, &left.reader(), &right.reader(), [], &mut native)
                .antijoin(&args, shapes, context)?;
            assert_eq!(native.finish().rows_as_words(), Vec::<Vec<u64>>::new());
            let mut custom = store.write(&prepared, left_count.into());
            pairs::open(&distinct, &left.reader(), &right.reader(), [], &mut custom)
                .antijoin(&args, shapes, context)?;
            assert_eq!(
                custom.finish().rows_as_words(),
                vec![key; left_count],
                "sizes {left_count}, {right_count}"
            );
        }
    }
    Ok(())
}

fn compare<P, C>(probes: &P, fields: &[C], left: RowNumber, right: RowNumber) -> RowHit
where
    P: CompositeProbeBindingServicePort,
    C: ColumnReadServicePort,
{
    P::Reader::from((probes, fields, fields)).key_match(left, right)
}

#[test]
fn single_key_filters_nulls_on_tiny_postings_and_reversed_scans() -> Result<(), OperatorFault> {
    let shape = crate::test_dispatch::numeric_shape(1);
    let args = AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["0".to_owned().into()],
        right_on: vec!["0".to_owned().into()],
    };
    let worker = crate::operator_catalog::concepts::paired_columns::factory::new(
        Off,
        crate::operator_catalog::concepts::ordered_match_groups::factory::new(
            Off,
            crate::operator_catalog::concepts::ordered_match_keys::factory::new(Off),
        ),
        crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
        DistinctNulls(7.into()),
    );
    let mut store = Store::<false>::default();
    let prepared = store.prepare(&shape);
    let shapes = AntijoinShapes {
        left: &shape,
        right: &shape,
    };
    let context = AntijoinContext {
        file_domain: FileDomain::General,
        phase: PairPhase::CrossFile,
        right_reaches: &[KeyReach::EveryPiece],
    };
    let left = TestTable::from_rows(&shape, &[&[7], &[9], &[8], &[7], &[9]]);
    // Raw equality excludes 9. The selected null and the absent key both survive.
    for count in [2, 16, 4096] {
        let mut rows = vec![[9_u64].as_slice(); count];
        rows[0] = &[7];
        let right = TestTable::from_rows(&shape, &rows);
        let mut writer = store.write(&prepared, 5.into());
        pairs::open(&worker, &left.reader(), &right.reader(), [], &mut writer)
            .antijoin(&args, shapes, context)?;
        assert_eq!(writer.finish().rows_as_words(), [[7], [8], [7]]);
    }
    for rows in [4, 5] {
        let right = ZeroPostingsRawTable {
            kinds: &[CellKind::Number],
            cols: &[&[7, 9, 9, 9, 9]],
            rows,
        };
        let mut writer = store.write(&prepared, 5.into());
        pairs::open(&worker, &left.reader(), &right, [], &mut writer)
            .antijoin(&args, shapes, context)?;
        assert_eq!(writer.finish().rows_as_words(), [[7], [8], [7]]);
    }
    Ok(())
}

#[test]
fn a_clean_file_key_can_be_elided_only_when_it_matches_itself() -> Result<(), OperatorFault> {
    let shape = Shape::from(vec![
        ShapeColumn {
            name: "file".to_owned().into(),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: "value".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    let args = AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["file".to_owned().into(), "value".to_owned().into()],
        right_on: vec!["file".to_owned().into(), "value".to_owned().into()],
    };
    let mut store = Store::<false>::default();
    let prepared = store.prepare(&shape);
    for (file, count, expected) in [
        (7, 0, Vec::new()),
        (7, 3, vec![vec![7, 9], vec![7, 7], vec![7, 8]]),
        (6, 3, vec![vec![6, 7], vec![6, 8]]),
    ] {
        let worker = crate::operator_catalog::concepts::paired_columns::factory::new(
            Off,
            crate::operator_catalog::concepts::ordered_match_groups::factory::new(
                Off,
                crate::operator_catalog::concepts::ordered_match_keys::factory::new(Off),
            ),
            crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
            DistinctNulls(7.into()),
        );
        let rows: [&[u64]; 3] = [&[file, 9], &[file, 7], &[file, 8]];
        let left = TestTable::from_rows(&shape, &rows[..count]);
        let right = TestTable::from_rows(&shape, &[&[file, 9], &[file, 7]]);
        let mut writer = store.write(&prepared, 3.into());
        pairs::open(&worker, &left.reader(), &right.reader(), [], &mut writer).antijoin(
            &args,
            AntijoinShapes {
                left: &shape,
                right: &shape,
            },
            FileDomain::SingleFileClean.into(),
        )?;
        assert_eq!(writer.finish().rows_as_words(), expected);
    }
    Ok(())
}

#[test]
fn a_refinement_cannot_match_unequal_words_on_either_side_of_the_index() {
    let policy = DistinctNulls(7.into());
    let constant = RawWordCursor(&[4, 4, 4, 4]);
    let varying = RawWordCursor(&[1, 2, 7, 1]);
    for width in 1..=4 {
        let mut fields = vec![constant; width];
        fields[width - 1] = varying;
        assert_eq!(compare(&policy, &fields, 0.into(), 1.into()), RowHit::Miss);
        assert_eq!(compare(&policy, &fields, 1.into(), 0.into()), RowHit::Miss);
        assert_eq!(compare(&policy, &fields, 2.into(), 2.into()), RowHit::Miss);
        assert_eq!(compare(&policy, &fields, 0.into(), 3.into()), RowHit::Hit);
    }
}

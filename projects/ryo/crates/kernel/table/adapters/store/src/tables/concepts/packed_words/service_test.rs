//! Unit tests for `packed_words` compact encodings, payload byte widths, and zero-copy transfer.

use super::types::Words;
use crate::tables::concepts::packed_table::types::PackedTable;
use crate::tables::concepts::packed_words::types::PackedCell;
use crate::tables::concepts::packed_words::types::PackedPrefix;
use crate::tables::constants::NULL_WORD;
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::PackedColumn;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::sync::Arc;

/// Returns the raw payload pointer for identity checks on retained allocations.
fn full_ptr(words: &Words) -> Option<*const CellWord> {
    match words {
        Words::Full(cells) => Some(cells.as_ptr()),
        Words::Constant(_)
        | Words::Sequence(_)
        | Words::Byte(_, _)
        | Words::Short(_, _)
        | Words::Int(_, _) => None,
    }
}

/// Checks the 6 discriminated `Words` variants and their retained payload byte widths.
fn assert_packed_variants(packed: &PackedTable, full_origin_ptr: *const CellWord) {
    let cols = &packed.columns;
    assert_eq!(cols.len(), 6);
    assert!(matches!(cols[0].words, Words::Constant(_)));
    assert_eq!(cols[0].words.payload_bytes(), Count::from(0));
    assert!(matches!(cols[1].words, Words::Sequence(_)));
    assert_eq!(cols[1].words.payload_bytes(), Count::from(0));
    assert!(matches!(cols[2].words, Words::Byte(_, _)));
    assert_eq!(cols[2].words.payload_bytes(), Count::from(4));
    assert!(matches!(cols[3].words, Words::Short(_, _)));
    assert_eq!(cols[3].words.payload_bytes(), Count::from(8));
    assert!(matches!(cols[4].words, Words::Int(_, _)));
    assert_eq!(cols[4].words.payload_bytes(), Count::from(16));
    assert!(matches!(cols[5].words, Words::Full(_)));
    assert_eq!(cols[5].words.payload_bytes(), Count::from(32));
    assert_eq!(full_ptr(&cols[5].words), Some(full_origin_ptr));
}

/// Builds 6 discriminating 4-row columns targeting `Constant`, `Sequence`, `Byte`, `Short`, `Int`, `Full`.
fn discriminating_columns() -> [Vec<CellWord>; 6] {
    let mut full_col = Vec::with_capacity(4);
    full_col.extend_from_slice(&[
        CellWord::from(0_u64),
        NULL_WORD,
        CellWord::from(1_u64 << 40_u32),
        CellWord::from(7_u64),
    ]);
    assert_eq!(full_col.len(), full_col.capacity());
    [
        vec![CellWord::from(42_u64); 4],
        vec![
            CellWord::from(100_u64),
            CellWord::from(101_u64),
            CellWord::from(102_u64),
            CellWord::from(103_u64),
        ],
        vec![
            CellWord::from(1000_u64),
            CellWord::from(1010_u64),
            CellWord::from(1005_u64),
            CellWord::from(1255_u64),
        ],
        vec![
            CellWord::from(500_u64),
            CellWord::from(800_u64),
            CellWord::from(66_035_u64),
            CellWord::from(500_u64),
        ],
        vec![
            CellWord::from(10_u64),
            CellWord::from(70_010_u64),
            CellWord::from(1_000_010_u64),
            CellWord::from(10_u64),
        ],
        full_col,
    ]
}

#[test]
fn every_packed_form_reads_back_the_word_written() {
    let stores = crate::tables::types_test::stores(crate::tables::types_test::pool::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[
        ("c_const", CellKind::Number),
        ("c_seq", CellKind::Number),
        ("c_byte", CellKind::Number),
        ("c_short", CellKind::Number),
        ("c_int", CellKind::Number),
        ("c_full", CellKind::Number),
    ]);
    let prepared = store.prepare(&shape);

    let [const_col, seq_col, byte_col, short_col, int_col, full_col] = discriminating_columns();
    let full_origin_ptr = full_col.as_ptr();

    let mut writer = store.write(&prepared, RowCount::from(4));
    for row in 0..4 {
        writer.row(&[
            const_col[row],
            seq_col[row],
            byte_col[row],
            short_col[row],
            int_col[row],
            full_col[row],
        ]);
    }
    let table = writer.finish();

    let packed = match store.pack(
        &table,
        CellWord::from(1_u64),
        [
            PackedColumn::Translated(const_col.clone()),
            PackedColumn::Translated(seq_col.clone()),
            PackedColumn::Translated(byte_col.clone()),
            PackedColumn::Translated(short_col.clone()),
            PackedColumn::Translated(int_col.clone()),
            PackedColumn::Translated(full_col),
        ],
    ) {
        Ok(block) => block,
        Err(error) => panic!("pack failed: {error:?}"),
    };
    assert_packed_variants(&packed, full_origin_ptr);

    let expected_cols = [&const_col, &seq_col, &byte_col, &short_col, &int_col];
    for (col_idx, expected) in expected_cols.iter().enumerate() {
        let col_num = ColumnNumber::from(u32::try_from(col_idx).expect("col fits u32"));
        for row in 0_u32..4 {
            let idx = usize::try_from(row).expect("row fits usize");
            assert_eq!(
                crate::tables::concepts::packed_reader::factory::new(&packed, &Off)
                    .cell(RowNumber::from(row), col_num),
                expected[idx]
            );
        }
    }
    assert_eq!(
        crate::tables::concepts::packed_reader::factory::new(&packed, &Off)
            .cell(RowNumber::from(1), ColumnNumber::from(5)),
        NULL_WORD
    );

    // Passing Original over a single-piece population retains exact Arc<Words> identity after source release.
    let pop = match store.population(&prepared, &[&packed]) {
        Ok(assembled) => assembled,
        Err(error) => panic!("population failed: {error:?}"),
    };
    let original_arc = Arc::clone(&packed.columns[5]);
    let repacked = match store.pack(
        &pop,
        CellWord::from(1_u64),
        core::iter::repeat_with(|| PackedColumn::Original).take(6),
    ) {
        Ok(block) => block,
        Err(error) => panic!("repack failed: {error:?}"),
    };
    store.release(pop);
    assert!(Arc::ptr_eq(&repacked.columns[5], &original_arc));

    let slice_packed = Words::from(byte_col.as_slice());
    let owned_packed = Words::from(byte_col);
    assert_eq!(
        CellWord::from(PackedCell(&slice_packed, RowNumber::from(3))),
        CellWord::from(PackedCell(&owned_packed, RowNumber::from(3)))
    );

    assert_eq!(
        crate::tables::concepts::packed_reader::factory::new(&packed, &Off)
            .cell(RowNumber::from(10), ColumnNumber::from(0)),
        NULL_WORD
    );
    assert_eq!(
        crate::tables::concepts::packed_reader::factory::new(&packed, &Off)
            .cell(RowNumber::from(10), ColumnNumber::from(1)),
        NULL_WORD
    );
}

#[test]
fn deltas_at_and_above_each_width_retain_exact_high_words() {
    for (span, bytes) in [
        (255_u64, 1_usize),
        (256, 2),
        (65535, 2),
        (65536, 4),
        (u64::from(u32::MAX), 4),
        (1_u64 << 32_u32, 8),
    ] {
        let input = [
            NULL_WORD,
            CellWord::from(u64::MAX - span),
            CellWord::from(u64::MAX - 1),
        ];
        for packed in [Words::from(input.as_slice()), Words::from(input.to_vec())] {
            assert_eq!(usize::from(packed.payload_bytes()), bytes * input.len());
            let mut decoded: Vec<CellWord> = Vec::new();
            decoded.extend([PackedPrefix(&packed, RowCount::from(input.len()))]);
            assert_eq!(decoded, input);
        }
    }
}

#[test]
fn out_of_range_reads_agree_with_null_padding() {
    // Out-of-range `at` and `append` agree across Byte, Short, Int, and Full encodings.
    let [_, _, b_col, s_col, i_col, f_col] = discriminating_columns();
    for encoded in [
        Words::from(b_col),
        Words::from(s_col),
        Words::from(i_col),
        Words::from(f_col),
    ] {
        assert_eq!(
            CellWord::from(PackedCell(&encoded, RowNumber::from(10))),
            NULL_WORD
        );
        let mut buf: Vec<CellWord> = Vec::new();
        buf.extend([PackedPrefix(&encoded, RowCount::from(6))]);
        assert_eq!(buf.len(), 6);
        assert_eq!(buf[4], NULL_WORD);
        assert_eq!(buf[5], NULL_WORD);
    }
}

#[test]
fn compact_encoding_preserves_equal_cells() {
    check(&super::factory::new(Off));
}
fn check(service: &impl super::interface::PackedWordsServicePort) {
    let key = CellWord::from(19_u64);
    assert_eq!(service.encode(&[key, key]), Words::Constant(key));
}

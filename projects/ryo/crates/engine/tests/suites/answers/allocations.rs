//! Reusing a recorded spelling must not allocate another owned string, and retaining snapshots
//! across many distinct paths and symbols must scale linearly without quadratic copying.
use crate::subject::answers::interface::AnswersServicePort as _;
use crate::subject::answers::types::{AnswerText, AnswerWord, AnswerWords, AnswerWordsIndex};
use dhat::HeapStats;
use instrumentation::Off;
use ryo_language::author::types::SourcePath;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::CellWord;
use std::hint;

#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let publisher = crate::subject::answers::factory::new(Off);
    let mut words = AnswerWordsIndex::default();
    let spelling = TextBytes::from(&b"known"[..]);
    let expected = publisher
        .intern_symbol(&mut words, spelling)
        .expect("initial entry");
    let _profiler = crate::profile("answers/repeated_symbol");
    let before = HeapStats::get();
    for _ in 0_u32..1024 {
        let got = publisher
            .intern_symbol(&mut words, hint::black_box(spelling))
            .expect("existing entry");
        assert_eq!(expected, got);
    }
    let after = HeapStats::get();
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}

#[test]
fn snapshot_scaling_retains_prefix_without_quadratic_growth() {
    if !crate::isolated(concat!(
        module_path!(),
        "::snapshot_scaling_retains_prefix_without_quadratic_growth"
    )) {
        return;
    }
    let publisher = crate::subject::answers::factory::new(Off);
    let count = 200_usize;
    let paths: Vec<String> = (0_usize..count)
        .map(|idx| format!("src/mod_{idx:03}.rs"))
        .collect();
    let symbols: Vec<String> = (0_usize..count)
        .map(|idx| format!("sym_{idx:03}"))
        .collect();

    let _profiler = crate::profile("answers/snapshot_scaling");
    let before = HeapStats::get();
    let mut words = AnswerWordsIndex::default();
    let mut snapshots = Vec::with_capacity(count);
    for (idx, (path, symbol)) in paths.iter().zip(symbols.iter()).enumerate() {
        let p_id = publisher
            .intern_path(&mut words, SourcePath::from(path.as_str()))
            .expect("intern path");
        let s_id = publisher
            .intern_symbol(&mut words, TextBytes::from(symbol.as_bytes()))
            .expect("intern symbol");
        assert_eq!(usize::try_from(u32::from(p_id)), Ok(idx));
        assert_eq!(usize::try_from(u32::from(s_id)), Ok(idx));
        snapshots.push(AnswerWords::from(&words));
    }
    drop(words);
    let after_drop_index = HeapStats::get();

    // Persistent 32-way prefix sharing retains at most O(N * log32(N)) nodes (~400 KB) and ~1200 blocks
    // (quadratic CoW copying Vec + HashMaps across 200 snapshots would retain > 1.3 MB and thousands of blocks).
    let added_blocks = after_drop_index.total_blocks - before.total_blocks;
    let retained_bytes = after_drop_index.curr_bytes - before.curr_bytes;
    assert!(
        added_blocks <= 1600,
        "expected linear O(N) block allocations, got {added_blocks}"
    );
    assert!(
        retained_bytes <= 650_000,
        "expected non-quadratic retained bytes across 200 snapshots, got {retained_bytes}"
    );

    // Every one of the 200 retained snapshots resolves all prefix entries and rejects later ones.
    for (snap_idx, snap) in snapshots.iter().enumerate() {
        let read = publisher.read(snap);
        for check_idx in 0_usize..=snap_idx {
            let cell = CellWord::from(u64::try_from(check_idx).unwrap_or(u64::MAX));
            assert_eq!(
                publisher.path(&read, cell),
                AnswerWord::Known(AnswerText::from(paths[check_idx].clone()))
            );
            assert_eq!(
                publisher.text(&read, cell),
                AnswerWord::Known(AnswerText::from(symbols[check_idx].clone()))
            );
        }
        let next_cell = CellWord::from(u64::try_from(snap_idx + 1).unwrap_or(u64::MAX));
        assert_eq!(publisher.path(&read, next_cell), AnswerWord::Unknown);
        assert_eq!(publisher.text(&read, next_cell), AnswerWord::Unknown);
    }
}

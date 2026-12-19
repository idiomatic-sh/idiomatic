//! Reading a single symbol must never allocate a vocabulary.
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::terms::interface::TermsServicePort as _;
use ryo_relations::terms::types::{ParameterKind, SymbolMeaning};
use std::hint;

/// Measure the public reader with a fresh heap profiler.
fn measure_terms() {
    let terms = crate::composition::catalog(Off).terms();
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    let symbol = hint::black_box(terms.term_symbol(hint::black_box(ParameterKind::Receiver)));
    let meaning = hint::black_box(terms.symbol_meaning(symbol));
    let after = HeapStats::get();
    assert_eq!(u32::from(symbol), 0xffff_0100);
    assert_eq!(meaning, SymbolMeaning::Word("receiver".into()));
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}

ryo_replay::allocation_cases! {
    fn parameter_lookup_borrows_static_text() {
        measure_terms();
    }
}

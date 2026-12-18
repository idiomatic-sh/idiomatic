//! Borrow vocabulary entries without allocating on either hits or misses.
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as _;
use ryo_operators::operator_catalog::types::OperatorLookup;

#[test]
fn vocabulary_lookups_borrow_static_spellings() {
    if !crate::isolated(concat!(
        module_path!(),
        "::vocabulary_lookups_borrow_static_spellings"
    )) {
        return;
    }
    let _profiler = Profiler::builder().testing().build();
    let catalog = crate::run_factory::operator_catalog(Off);
    assert_ne!(catalog.operators(), []);
    let before = HeapStats::get();
    for _ in 0_u32..64 {
        for &name in std::hint::black_box(catalog.operators()) {
            let word = std::hint::black_box(catalog.word(name));
            assert_eq!(catalog.find(word), OperatorLookup::Named(name));
        }
        assert_eq!(
            catalog.find(std::hint::black_box("unknown_operator".into())),
            OperatorLookup::Unknown
        );
    }
    let after = HeapStats::get();
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}

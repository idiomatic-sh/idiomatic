//! Key dispatch should only traverse the declared arms.
use dhat::Profiler;
use instrumentation::Off;
use ryo_language::walk::{factory, interface::WalkServicePort as _};

ryo_replay::allocation_cases! {
 fn walk_key_selection_borrows_the_declared_columns() {
   measure();
 }
}
/// Measure allocations while exercising the walk.
fn measure() {
    let _profiler = Profiler::builder().testing().build();
    let selector = factory::new(&Off);
    let keys = crate::fill_fixture::link_keys();
    let [source, target] = keys;
    let before = crate::blocks();
    let retained = crate::live_bytes();
    assert_eq!(usize::from(selector.key_ordinal(&keys, target)), 2);
    assert_eq!(usize::from(selector.key_ordinal(&[source], target)), 0);
    assert_eq!(crate::blocks(), before);
    assert_eq!(crate::live_bytes(), retained);
}

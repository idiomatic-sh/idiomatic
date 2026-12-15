//! Repeated publication of a retained suffix shares the original backing storage.
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{BodyMatch, FrozenDictionary};
#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let service = ryo_symbols::factory::new(instrumentation::Off);
    let mut words = service.layer(&FrozenDictionary::default());
    for slot in 0_u32..128 {
        let _id = service.intern(&mut words, slot.to_le_bytes().as_slice().into());
        drop(service.share(&words));
    }
    let retained = service.share(&words);
    let _profiler = dhat::Profiler::builder().testing().build();
    let before = dhat::HeapStats::get();
    for _ in 0_u32..1024 {
        let view = std::hint::black_box(service.share(&words));
        assert_eq!(BodyMatch::from((&retained, &view)), BodyMatch::Shared);
    }
    let after = dhat::HeapStats::get();
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}

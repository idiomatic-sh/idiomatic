//! Live and frozen reads lend the packed bytes without allocating.
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextLookup};
#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let service = {
        let history = ryo_symbols::history::factory::new(Off);
        let lookup = ryo_symbols::lookup::factory::new(Off, history);
        ryo_symbols::factory::new(Off, lookup)
    };
    let mut words = service.layer(&FrozenDictionary::default());
    for slot in 0_u32..1024 {
        let _id = service.intern(&mut words, slot.to_le_bytes().as_slice().into());
    }
    let frozen = service.share(&words);
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    for slot in 0_u32..1024 {
        let bytes = slot.to_le_bytes();
        let text = bytes.as_slice().into();
        assert_eq!(service.find(&words, text), TextLookup::Found(slot.into()));
        assert_eq!(service.text(&frozen, slot.into()), text);
    }
    let after = HeapStats::get();
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}

//! A cleared dictionary reuses its packed bytes, offsets and membership table.

use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextLookup};
#[test]
fn intern_allocations_independent_of_n() {
    if !crate::isolated(concat!(
        module_path!(),
        "::intern_allocations_independent_of_n"
    )) {
        return;
    }
    let symbols = {
        let history = ryo_symbols::history::factory::new(Off);
        let lookup = ryo_symbols::lookup::factory::new(Off, history);
        ryo_symbols::factory::new(Off, lookup)
    };
    let input: Vec<Vec<u8>> = (0_u32..4096_u32)
        .map(|n| format!("word-{n}").into_bytes())
        .collect();
    let mut words = symbols.layer(&FrozenDictionary::default());
    for word in &input {
        let _id = symbols.intern(&mut words, word.as_slice().into());
    }
    let _profiler = Profiler::builder().testing().build();
    for size in [1024, 4096] {
        symbols.clear(&mut words);
        let before = HeapStats::get();
        for word in input.iter().take(size) {
            let text = word.as_slice().into();
            let id = symbols.intern(&mut words, text);
            assert_eq!(symbols.find(&words, text), TextLookup::Found(id));
            assert_eq!(symbols.text(&words, id), text);
        }
        let count = symbols.count(&words);
        let after = HeapStats::get();
        assert_eq!(u64::from(count), u64::try_from(size).unwrap());
        assert_eq!(after.total_blocks - before.total_blocks, 0);
        assert_eq!(after.total_bytes - before.total_bytes, 0);
        assert_eq!(after.curr_bytes, before.curr_bytes);
    }
}

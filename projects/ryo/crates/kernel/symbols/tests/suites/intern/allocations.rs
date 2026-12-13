//! A cleared dictionary reuses its packed bytes, offsets and membership table.

use ryo_symbols::{Dictionaries as _, DictionaryFactory};
use ryo_symbols::{FrozenDictionary, Intern as _, Lookup as _, TextLookup, intern::service::clear};

#[test]
fn intern_allocations_independent_of_n() {
    let input: Vec<Vec<u8>> = (0_u32..4096_u32)
        .map(|n| format!("word-{n}").into_bytes())
        .collect();
    let mut words =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    for word in &input {
        let _id = words.intern(word.as_slice().into());
    }
    let _profiler = dhat::Profiler::builder().testing().build();
    for size in [1024, 4096] {
        clear(&mut words);
        let before = dhat::HeapStats::get();
        for word in input.iter().take(size) {
            let text = word.as_slice().into();
            let id = words.intern(text);
            assert_eq!(words.find(text), TextLookup::Found(id));
            assert_eq!(words.text(id), text);
        }
        let count = words.count();
        let after = dhat::HeapStats::get();
        assert_eq!(u64::from(count), u64::try_from(size).unwrap());
        assert_eq!(after.total_blocks - before.total_blocks, 0);
        assert_eq!(after.total_bytes - before.total_bytes, 0);
        assert_eq!(after.curr_bytes, before.curr_bytes);
    }
}

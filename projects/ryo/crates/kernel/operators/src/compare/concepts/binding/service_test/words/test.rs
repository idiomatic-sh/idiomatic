//! The scalar word adapter must preserve the path and the worker's actual dictionary.
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};

#[test]
fn scalar_reads_and_writes_use_the_configured_worker() {
    let dictionaries = ryo_symbols::factory::new(instrumentation::Off);
    let mut base = dictionaries.layer(&FrozenDictionary::default());
    let shared = dictionaries.intern(&mut base, b"shared".as_slice().into());
    let frozen = dictionaries.freeze(base);
    let mut worker = crate::test_worker::Context {
        dictionary: dictionaries.layer(&frozen),
        dictionaries,
        rendered: std::collections::BTreeMap::new(),
        bytes: b"source bytes".to_vec(),
    };
    let local = check(&mut worker, shared);
    assert_eq!(&worker.dictionary[local], b"local");
    assert_eq!(&frozen[shared], b"shared");
}

fn check(service: &mut impl ScalarWordsServicePort, shared: TextId) -> TextId {
    assert_eq!(
        service.path(7_u64.into()),
        b"django/input.py".as_slice().into()
    );
    assert_eq!(&service.symbols()[shared], b"shared");
    assert_eq!(service.intern_word(b"shared".as_slice().into()), shared);
    let local = service.intern_word(b"local".as_slice().into());
    assert_ne!(local, shared);
    assert_eq!(service.intern_word(b"local".as_slice().into()), local);
    assert_eq!(&service.symbols()[local], b"local");
    local
}

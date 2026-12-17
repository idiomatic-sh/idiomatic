//! The scalar word adapter must preserve the path and the worker's actual dictionary.
use super::interface::ScalarWordsServicePort;
use crate::test_worker::Context;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use std::collections::BTreeMap;

#[test]
fn scalar_reads_and_writes_use_the_configured_worker() {
    let dictionaries = crate::kernel_fixture::symbols(Off);
    let mut base = dictionaries.layer(&FrozenDictionary::default());
    let shared = dictionaries.intern(&mut base, b"shared".as_slice().into());
    let frozen = dictionaries.freeze(base);
    let mut worker = Context {
        dictionary: dictionaries.layer(&frozen),
        dictionaries,
        rendered: BTreeMap::new(),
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

//! Root exports and reads from mutable and frozen dictionaries.

use ryo_symbols::{
    BodyMatch, FrozenDictionary, Intern as _, Lookup as _, TextBytes, TextCount, TextId,
    TextLookup,
    intern::service::{base, clear, freeze, share},
    lookup::service::{count_from_le_bytes, same},
};
use ryo_symbols::{Dictionaries as _, DictionaryFactory};

#[test]
fn root_contract() {
    fn copy_hash<T>(value: T) -> T
    where
        T: Copy + Eq + core::hash::Hash + core::fmt::Debug,
    {
        value
    }
    fn ordered<T>(value: T) -> T
    where
        T: Ord,
    {
        value
    }
    let mut words =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let text = copy_hash(TextBytes::from(b"word".as_slice()));
    let id: TextId = ordered(copy_hash(words.intern(text)));
    let count: TextCount = ordered(copy_hash(count_from_le_bytes(1_u64.to_le_bytes())));
    assert_eq!(count, words.count());
    let frozen = share(&words);
    assert_eq!(copy_hash(frozen.find(text)), TextLookup::Found(id));
    assert_eq!(frozen.text(id), words.text(id));
    let mut worker = DictionaryFactory::new(instrumentation::Off).seeded(&frozen);
    assert_eq!(worker.intern(text), id);
    clear(&mut words);
    assert_eq!(words.find(text), TextLookup::Missing);
    let layer = DictionaryFactory::new(instrumentation::Off).layer(&frozen);
    assert_eq!(
        ordered(copy_hash(same(base(&layer), &frozen))),
        BodyMatch::Shared
    );
    assert_eq!(freeze(worker).text(id), text);
}

/// Verify the real lookup's source and call count inside a component dispatch.
#[test]
fn measured_worker_lookup_enters_the_dictionary_once() -> Result<(), ryo_replay::ReplayError> {
    use instrumentation::Instruments as _;
    use ryo_replay::{Capture, OperationId, RecordingKit};
    let subject = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/intern");
    for corpus in Capture::corpus_manifests(&subject)? {
        let capture = Capture::load(&corpus.manifest)?;
        let operation = OperationId::new("symbols.lookup.hit");
        let recorder = RecordingKit::default();
        let kit = recorder.at_point("symbols.find");
        let mut words = DictionaryFactory::new(kit.clone()).layer(&FrozenDictionary::default());
        let spelling = TextBytes::from(b"word".as_slice());
        let id = words.intern(spelling);
        assert!(recorder.verify_points(&capture, operation).is_err());
        let dispatch = |key| kit.measure_component("item.fill".into(), &[], || words.find(key));
        assert_eq!(dispatch(spelling), TextLookup::Found(id));
        recorder.verify_points(&capture, operation)?;
        assert_eq!(
            dispatch(TextBytes::from(b"absent".as_slice())),
            TextLookup::Missing
        );
        let error = recorder
            .verify_points(&capture, operation)
            .expect_err("duplicate lookup");
        assert!(error.to_string().contains("observed 2"), "{error}");
    }
    Ok(())
}

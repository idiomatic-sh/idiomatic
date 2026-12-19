//! Root exports and reads from mutable and frozen dictionaries.

use core::fmt::Debug;
use core::hash::Hash;
use instrumentation::{Instruments as _, Off};
use ryo_replay::{Capture, OperationId, RecordingKit, ReplayError};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{
    BodyMatch, FrozenDictionary, TextBytes, TextCount, TextId, TextLookup,
};
use std::path::Path;
#[test]
fn root_contract() {
    fn copy_hash<T>(value: T) -> T
    where
        T: Copy + Eq + Hash + Debug,
    {
        value
    }
    fn ordered<T>(value: T) -> T
    where
        T: Ord,
    {
        value
    }
    let symbols = crate::support::intern::factory::symbols(Off);
    let mut words = symbols.layer(&FrozenDictionary::default());
    let text = copy_hash(TextBytes::from(b"word".as_slice()));
    let id: TextId = ordered(copy_hash(symbols.intern(&mut words, text)));
    let count: TextCount = ordered(copy_hash(TextCount::from(1_u64.to_le_bytes())));
    assert_eq!(count, symbols.count(&words));
    let frozen = symbols.share(&words);
    assert_eq!(
        copy_hash(symbols.find(&frozen, text)),
        TextLookup::Found(id)
    );
    assert_eq!(symbols.text(&frozen, id), symbols.text(&words, id));
    let mut worker = symbols.seeded(&frozen);
    assert_eq!(symbols.intern(&mut worker, text), id);
    symbols.clear(&mut words);
    assert_eq!(symbols.find(&words, text), TextLookup::Missing);
    let layer = symbols.layer(&frozen);
    assert_eq!(
        ordered(copy_hash(BodyMatch::from((symbols.base(&layer), &frozen)))),
        BodyMatch::Shared
    );
    assert_eq!(symbols.text(&symbols.freeze(worker), id), text);
}

/// Verify the real lookup's source and call count inside a component dispatch.
#[test]
fn measured_worker_lookup_enters_the_dictionary_once() -> Result<(), ReplayError> {
    let subject = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/intern");
    for corpus in Capture::corpus_manifests(&subject)? {
        let capture = Capture::load(&corpus.manifest)?;
        let operation = OperationId::new("symbols.lookup.hit");
        let recorder = RecordingKit::default();
        let kit = recorder.at_point("symbols.find");
        let symbols = crate::support::intern::factory::symbols(kit.clone());
        let mut words = symbols.layer(&FrozenDictionary::default());
        let spelling = TextBytes::from(b"word".as_slice());
        let id = symbols.intern(&mut words, spelling);
        assert!(recorder.verify_points(&capture, operation).is_err());
        let dispatch =
            |key| kit.measure_component("item.fill".into(), &[], || symbols.find(&words, key));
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

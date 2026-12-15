//! Sibling branches retain separate membership at reused IDs.
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextLookup};
#[test]
fn public_contract() {
    let service = ryo_symbols::factory::new(Off);
    let mut words = service.layer(&FrozenDictionary::default());
    for slot in 0_u32..128 {
        assert_eq!(
            service.intern(&mut words, slot.to_le_bytes().as_slice().into()),
            slot.into()
        );
        drop(service.share(&words));
    }
    let origin = service.freeze(words);
    for (current, other) in [(b"one", b"two"), (b"two", b"one")] {
        let mut worker = service.seeded(&origin);
        let id = service.intern(&mut worker, current.as_slice().into());
        assert_eq!(id, 128.into());
        drop(service.share(&worker));
        let _next = service.reserve(&mut worker, other.as_slice().into());
        let child = service.freeze(worker);
        assert_eq!(
            service.find(&child, current.as_slice().into()),
            TextLookup::Found(id)
        );
        assert_eq!(
            service.find(&child, other.as_slice().into()),
            TextLookup::Missing
        );
        assert_eq!(
            service.find(&origin, current.as_slice().into()),
            TextLookup::Missing
        );
        for slot in 0_u32..128 {
            assert_eq!(
                service.text(&child, slot.into()),
                slot.to_le_bytes().as_slice().into()
            );
        }
    }
}

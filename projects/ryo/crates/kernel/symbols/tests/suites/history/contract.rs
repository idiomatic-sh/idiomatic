//! Sibling branches retain separate membership at reused IDs.
use instrumentation::Off;
use ryo_symbols::history::interface::HistoryServicePort;
use ryo_symbols::history::types::{HistoryPart, HistoryParts, WriterLine};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::{
    FragmentHistory, FrozenDictionary, SpellingHash, TextBytes, TextLookup, VisibleSlots,
};
#[test]
fn public_contract() {
    check(&crate::support::intern::builder::symbols(Off));
    let lookup = ryo_symbols::lookup::factory::new(Off, LinearHistory);
    let alternate = ryo_symbols::factory::new(Off, lookup);
    check(&alternate);
    let indexed = crate::support::intern::builder::symbols(Off);
    exchange(&alternate, &indexed);
    exchange(&indexed, &alternate);
}

/// Search the retained segments directly, independent of the production history index.
#[derive(Clone)]
struct LinearHistory;

impl HistoryServicePort for LinearHistory {
    type Instruments = Off;
    fn publish_history(
        &self,
        prior: &FragmentHistory,
        part: HistoryPart<'_>,
        _: WriterLine,
    ) -> FragmentHistory {
        (prior, part).into()
    }
    fn historical_find(
        &self,
        history: &FragmentHistory,
        text: TextBytes<'_>,
        hash: SpellingHash,
        limit: VisibleSlots,
    ) -> TextLookup {
        assert_eq!(u64::from(hash), u64::from(SpellingHash::from(text)));
        HistoryParts::from(history)
            .flatten()
            .find_map(|(id, word)| {
                (u64::from(u32::from(id)) < u64::from(limit) && word == text)
                    .then_some(TextLookup::Found(id))
            })
            .unwrap_or(TextLookup::Missing)
    }
}

fn check(service: &impl InternServicePort) {
    let mut seed = service.layer(&FrozenDictionary::default());
    assert_eq!(
        service.intern(&mut seed, b"seed".as_slice().into()),
        0.into()
    );
    let mut middle = service.layer(&service.freeze(seed));
    let reserved = TextBytes::from(b"reserved".as_slice());
    let wide_bytes = [b'w'; 257];
    let wide = TextBytes::from(wide_bytes.as_slice());
    assert_eq!(service.reserve(&mut middle, reserved), 1.into());
    assert_eq!(service.intern(&mut middle, wide), 2.into());
    let mut last = service.layer(&service.freeze(middle));
    assert_eq!(
        service.intern(&mut last, b"leaf".as_slice().into()),
        3.into()
    );
    let view = service.freeze(last);
    assert_eq!(service.find(&view, wide), TextLookup::Found(2.into()));
    assert_eq!(service.text(&view, 1.into()), reserved);
    assert_eq!(service.find(&view, reserved), TextLookup::Missing);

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
                service.find(&child, slot.to_le_bytes().as_slice().into()),
                TextLookup::Found(slot.into())
            );
            assert_eq!(
                service.text(&child, slot.into()),
                slot.to_le_bytes().as_slice().into()
            );
        }
    }
}

/// A different worker can keep adding words to an existing frozen branch.
fn exchange(writer: &impl InternServicePort, reader: &impl InternServicePort) {
    let mut view = FrozenDictionary::default();
    for word in [b"seed", b"word", b"tail"] {
        let mut worker = writer.layer(&view);
        let _id = writer.intern(&mut worker, word.as_slice().into());
        view = writer.freeze(worker);
    }
    let old = TextBytes::from(b"word".as_slice());
    assert_eq!(reader.find(&view, old), TextLookup::Found(1.into()));
    let mut next = reader.layer(&view);
    assert_eq!(reader.intern(&mut next, old), 1.into());
    assert_eq!(
        reader.intern(&mut next, b"more".as_slice().into()),
        3.into()
    );
    let grown = reader.freeze(next);
    for word in [b"word", b"tail"] {
        let text = TextBytes::from(word.as_slice());
        assert_eq!(reader.find(&grown, text), writer.find(&view, text));
    }
}

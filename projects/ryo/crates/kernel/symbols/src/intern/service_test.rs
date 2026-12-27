//! Numbering and layer lifetime tests.
use super::types::TextIds;
use super::types::{
    DictionaryBytes, DictionaryRestoreFault, DictionarySnapshot, OwnedSuffix, PublishedView,
    ReadPrefix, SlotEndOffset,
};
use crate::history::types::HistoryPart;
use crate::intern::interface::InternServicePort;
use crate::intern::types::Dictionary;
use crate::lookup::interface::LookupServicePort;
use crate::lookup::types::FragmentHistory;
use crate::lookup::types::{
    ActiveFamily, BodyMatch, DictionaryView, EdgeTarget, FrozenDictionary, PendingLink, SlotBounds,
    SpellingHash, SymbolSnapshot, TextBytes, TextCount, TextId, TextLookup, ViewCount,
};
use crate::probe::interface::ProbeServicePort;
use core::cell::RefCell;
use instrumentation::Instruments;
use instrumentation::Off;
use std::panic;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
mod reads;
mod snapshots;

/// Spellings shared by two independent file layers.
fn vocabulary() -> FrozenDictionary {
    let symbols = symbols(Off);
    let mut words = symbols.layer(&FrozenDictionary::empty());
    for text in [
        b"".as_slice(),
        b"next-token",
        b"matching-delimiter",
        b"print",
        b"eval",
        b"print",
    ] {
        let _id = symbols.intern(&mut words, text.into());
    }
    symbols.freeze(words)
}

#[test]
fn a_base_text_keeps_its_base_code() {
    let symbols = symbols(Off);
    let mut file = symbols.layer(&vocabulary());
    assert_eq!(
        symbols.intern(&mut file, b"eval".as_slice().into()),
        4.into()
    );
    assert_eq!(symbols.intern(&mut file, b"".as_slice().into()), 0.into());
}

#[test]
fn a_file_text_is_coded_after_the_base_words_once() {
    let symbols = symbols(Off);
    let mut file = symbols.layer(&vocabulary());
    let text = b"new".as_slice().into();
    assert_eq!(symbols.intern(&mut file, text), 5.into());
    assert_eq!(symbols.intern(&mut file, text), 5.into());
}

#[test]
fn the_last_file_words_are_forgotten() {
    let symbols = symbols(Off);
    let mut file = symbols.layer(&vocabulary());
    let spelling = b"first".as_slice().into();
    let _id = symbols.intern(&mut file, spelling);
    symbols.clear(&mut file);
    assert_eq!(symbols.find(&file, spelling), TextLookup::Missing);
    assert_eq!(symbols.count(&file), 5.into());
}

#[test]
fn word_zero_is_the_empty_text() {
    let symbols = symbols(Off);
    let mut file = symbols.layer(&vocabulary());
    let empty = b"".as_slice().into();
    assert_eq!(symbols.text(&file, 0.into()), empty);
    assert_eq!(symbols.intern(&mut file, empty), 0.into());
}

#[test]
fn the_base_texts_follow_the_fixed_names() {
    let symbols = symbols(Off);
    let mut file = symbols.layer(&vocabulary());
    assert_eq!(
        symbols.intern(&mut file, b"print".as_slice().into()),
        3.into()
    );
    assert_eq!(
        symbols.intern(&mut file, b"eval".as_slice().into()),
        4.into()
    );
}

#[test]
fn reserved_empty_text_differs_from_interned_empty_text() {
    let symbols = symbols(Off);
    let mut file = symbols.layer(&FrozenDictionary::empty());
    let empty = TextBytes::from(b"".as_slice());
    let first = symbols.reserve(&mut file, empty);
    let id = symbols.intern(&mut file, empty);
    assert_ne!(id, first);
    assert_eq!(symbols.text(&file, first), symbols.text(&file, id));
    assert_eq!(symbols.find(&file, empty), TextLookup::Found(id));
}

#[test]
fn numbers_below_the_frozen_count_are_the_same_in_every_layer() {
    let symbols = symbols(Off);
    let frozen = vocabulary();
    for mut file in [symbols.layer(&frozen), symbols.layer(&frozen)] {
        assert_eq!(
            BodyMatch::from((symbols.base(&file), &frozen)),
            BodyMatch::Shared
        );
        assert_eq!(
            symbols.intern(&mut file, b"print".as_slice().into()),
            3.into()
        );
    }
}

/// Verify visibility for equal ordinary and reserved slots after a snapshot.
fn snapshot_contract(snapshot: impl FnOnce(Dictionary) -> Dictionary) {
    let symbols = symbols(Off);
    let mut root = symbols.layer(&vocabulary());
    let reserved_text = b"reserved".as_slice().into();
    let reserved = symbols.reserve(&mut root, reserved_text);
    let mut file = symbols.layer(&symbols.freeze(root));
    let additional = symbols.reserve(&mut file, reserved_text);
    let new_text = b"ordinary".as_slice().into();
    let new = symbols.intern(&mut file, new_text);
    let mut restored = snapshot(file);
    assert_eq!(symbols.find(&restored, reserved_text), TextLookup::Missing);
    assert_eq!(symbols.text(&restored, reserved), reserved_text);
    assert_eq!(symbols.text(&restored, additional), reserved_text);
    assert_eq!(symbols.find(&restored, new_text), TextLookup::Found(new));
    let ordinary = symbols.intern(&mut restored, reserved_text);
    assert_ne!(ordinary, reserved);
    assert_ne!(ordinary, additional);
}

#[test]
fn a_reserved_word_stays_reserved_across_freeze_and_layer() {
    let symbols = symbols(Off);
    snapshot_contract(|words| symbols.layer(&symbols.freeze(words)));
}

#[test]
fn a_reserved_word_stays_reserved_across_share_and_seeded() {
    let symbols = symbols(Off);
    snapshot_contract(|words| {
        let copy = symbols.seeded(&symbols.share(&words));
        assert_eq!(u64::from(symbols.count(symbols.base(&copy))), 0);
        assert_eq!(symbols.count(&copy), symbols.count(&words));
        copy
    });
}

#[test]
fn two_layers_give_one_id_to_different_own_texts() {
    let symbols = symbols(Off);
    let frozen = vocabulary();
    let mut first = symbols.layer(&frozen);
    let mut second = symbols.layer(&frozen);
    let id = symbols.intern(&mut first, b"a".as_slice().into());
    assert_eq!(symbols.intern(&mut second, b"b".as_slice().into()), id);
    assert_ne!(symbols.text(&first, id), symbols.text(&second, id));
}

#[test]
fn clear_gives_a_voided_id_to_another_text() {
    let symbols = symbols(Off);
    let mut file = symbols.layer(&vocabulary());
    let first = symbols.intern(&mut file, b"old".as_slice().into());
    symbols.clear(&mut file);
    let id = symbols.intern(&mut file, b"new".as_slice().into());
    assert_eq!(id, first);
    assert_eq!(symbols.text(&file, id), b"new".as_slice().into());
}

/// A full dictionary can still serve existing names, but neither kind of insertion may mutate it.
#[test]
fn exhaustion_rejects_new_slots_before_mutation() {
    let symbols = symbols(Off);
    let mut words = symbols.layer(&vocabulary());
    let existing = symbols.intern(&mut words, b"print".as_slice().into());
    let missing = TextBytes::from(b"overflow".as_slice());
    for end in [u64::from(u32::MAX) + 1, u64::MAX] {
        words.next = end.into();
        assert_eq!(
            symbols.intern(&mut words, b"print".as_slice().into()),
            existing
        );
        let _intern = panic::catch_unwind(AssertUnwindSafe(|| symbols.intern(&mut words, missing)))
            .expect_err("intern must reject an exhausted dictionary");
        let _reserve =
            panic::catch_unwind(AssertUnwindSafe(|| symbols.reserve(&mut words, missing)))
                .expect_err("reserve must reject an exhausted dictionary");
        assert_eq!(symbols.count(&words), end.into());
        assert!(
            matches!(words.own, OwnedSuffix::Empty),
            "overflow allocated a writable suffix"
        );
        assert_eq!(symbols.find(&words, missing), TextLookup::Missing);
    }
}

#[test]
fn stream_keeps_prefix_on_error() {
    let symbols = symbols(Off);
    let mut words = symbols.layer(&FrozenDictionary::empty());
    let events = RefCell::new(Vec::new());
    let stream = [
        Ok(b"a".as_slice()),
        Ok(b"a".as_slice()),
        Err(3_u8),
        Ok(b"tail".as_slice()),
    ];
    let input = stream
        .into_iter()
        .inspect(|_| events.borrow_mut().push("poll"));
    let mut ids = TextIds::empty();
    let result = symbols.intern_all(
        &mut super::types::InternBatch {
            words: &mut words,
            ids: &mut ids,
        },
        input,
    );
    assert_eq!(result, Err(3));
    assert_eq!(ids.0.as_slice(), [0.into(), 0.into()]);
    assert_eq!(*events.borrow(), ["poll", "poll", "poll"]);
    let mut empty = TextIds::empty();
    symbols
        .intern_all(
            &mut super::types::InternBatch {
                words: &mut words,
                ids: &mut empty,
            },
            Vec::<Result<Vec<u8>, u8>>::new(),
        )
        .unwrap();
    assert_eq!(empty.0.as_slice(), []);
}

/// Retained versions share membership roots and expose only their own visible IDs.
#[test]
fn retained_snapshots_share_pages_and_limit_visible_ids() {
    let symbols = symbols(Off);

    let mut worker = symbols.layer(&FrozenDictionary::empty());
    let mut snapshots: Vec<FrozenDictionary> = Vec::new();
    let mut sealed_transitions = 0_usize;
    for id in 0_u32..1024 {
        let bytes = id.to_le_bytes();
        let text = TextBytes::from(bytes.as_slice());
        let actual = if id.is_multiple_of(7) {
            symbols.reserve(&mut worker, text)
        } else {
            symbols.intern(&mut worker, text)
        };
        assert_eq!(actual, TextId::from(id));
        let OwnedSuffix::Allocated(worker_slots) = &worker.own else {
            panic!("a write created the suffix");
        };
        assert_eq!(
            crate::lookup::types::BoundaryCount::from(&worker_slots.boundaries)
                .0
                .saturating_sub(1),
            1,
            "a new write cannot copy the shared prefix"
        );
        let frozen = symbols.share(&worker);
        assert_eq!(
            BodyMatch::from((&symbols.share(&worker), &frozen)),
            BodyMatch::Shared
        );
        if let SymbolSnapshot::Persistent { history, .. } = frozen.0.as_ref() {
            assert!(matches!(
                &history.pending,
                PendingLink::Empty | PendingLink::Segment(_)
            ));
            if let PendingLink::Segment(part) = &history.pending {
                assert!(part.count.0 < 8);
            }
            if let Some(earlier) = snapshots.last()
                && let SymbolSnapshot::Persistent { history: older, .. } = earlier.0.as_ref()
                && let (EdgeTarget::Node(new), EdgeTarget::Node(old)) =
                    (&history.members.node, &older.members.node)
                && Arc::ptr_eq(old, new)
            {
                sealed_transitions += 1;
            }
        }
        snapshots.push(frozen);
    }
    assert!(
        sealed_transitions > 20,
        "unchanged root addresses across many unique additions prove bounded writes retain the index"
    );
    for (offset, snapshot) in snapshots.iter().enumerate() {
        let n = u32::try_from(offset).unwrap();
        for id in [0, n / 2, n] {
            let bytes = id.to_le_bytes();
            let expected = TextBytes::from(bytes.as_slice());
            assert_eq!(symbols.text(snapshot, TextId::from(id)), expected);
            let lookup = if id.is_multiple_of(7) {
                TextLookup::Missing
            } else {
                TextLookup::Found(TextId::from(id))
            };
            assert_eq!(symbols.find(snapshot, expected), lookup);
        }
        assert_eq!(
            symbols.find(snapshot, (n + 1).to_le_bytes().as_slice().into()),
            TextLookup::Missing
        );
    }
}

/// All children retain the same common index across several private writes and a reset.
#[test]
fn workers_share_one_index_at_the_common_seed_boundary() {
    let symbols = symbols(Off);

    let mut owner = symbols.layer(&FrozenDictionary::empty());
    for id in 0_u32..1023 {
        let _id = symbols.intern(&mut owner, id.to_le_bytes().as_slice().into());
        let _view = symbols.share(&owner);
    }
    let seed = symbols.freeze(owner);
    let SymbolSnapshot::Persistent {
        history: seed_history,
        ..
    } = seed.0.as_ref()
    else {
        panic!("fragmented seed");
    };
    let original = <&[u8]>::from(symbols.text(&seed, 1022.into())).as_ptr();
    let mut retained = Vec::new();
    for branch in 0_u32..16 {
        let mut worker = if branch.is_multiple_of(2) {
            symbols.layer(&seed)
        } else {
            symbols.seeded(&seed)
        };
        for edit in 0_u32..8 {
            let text = (1023 + 8 * branch + edit).to_le_bytes();
            let id = symbols.intern(&mut worker, text.as_slice().into());
            let view = symbols.share(&worker);
            assert_eq!(
                symbols.find(&view, text.as_slice().into()),
                TextLookup::Found(id)
            );
            assert_eq!(
                <&[u8]>::from(symbols.text(&view, 1022.into())).as_ptr(),
                original
            );
            let SymbolSnapshot::Persistent { history, .. } = view.0.as_ref() else {
                panic!("fragmented child");
            };
            if edit == 0 {
                let (ActiveFamily::Owned(previous), ActiveFamily::Owned(current)) =
                    (seed_history.family, history.family)
                else {
                    panic!("expected owned writer family");
                };
                assert_eq!(previous == current, branch == 0);
            }
            retained.push(view);
        }
        symbols.clear(&mut worker);
        assert_eq!(
            u64::from(symbols.count(&worker)),
            if branch.is_multiple_of(2) { 1023 } else { 0 }
        );
    }
    for (offset, view) in retained.iter().enumerate() {
        let branch = u32::try_from(offset / 8).unwrap();
        let other = (1023 + ((branch + 1) % 16) * 8).to_le_bytes();
        assert_eq!(
            symbols.find(view, other.as_slice().into()),
            TextLookup::Missing
        );
    }
}

/// Repeatedly forking a single child advances the existing size classes instead of indexing its ancestors.
#[test]
fn successive_single_child_layers_keep_the_parent_indexes() {
    let symbols = symbols(Off);

    let mut owner = symbols.layer(&FrozenDictionary::empty());
    for id in 0_u32..1024 {
        let _id = symbols.intern(&mut owner, id.to_le_bytes().as_slice().into());
    }
    let mut parent = symbols.freeze(owner);
    let original = <&[u8]>::from(symbols.text(&parent, 0.into())).as_ptr();
    let mut held = Vec::new();
    for id in 1024_u32..2048 {
        let mut worker = if id.is_multiple_of(2) {
            symbols.layer(&parent)
        } else {
            symbols.seeded(&parent)
        };
        let bytes = id.to_le_bytes();
        assert_eq!(
            symbols.intern(&mut worker, bytes.as_slice().into()),
            id.into()
        );
        let child = symbols.freeze(worker);
        if let (
            SymbolSnapshot::Persistent { seed: old, .. },
            SymbolSnapshot::Persistent { seed: new, .. },
        ) = (parent.0.as_ref(), child.0.as_ref())
        {
            assert!(Arc::ptr_eq(&old.0, &new.0));
        }
        assert_eq!(
            <&[u8]>::from(symbols.text(&child, 0.into())).as_ptr(),
            original
        );
        assert_eq!(
            symbols.find(&child, bytes.as_slice().into()),
            TextLookup::Found(id.into())
        );
        held.push(parent);
        parent = child;
    }
    assert_eq!(symbols.count(held.first().unwrap()), 1024.into());
    assert_eq!(symbols.count(&parent), 2048.into());
}

#[test]
fn a_slot_can_cross_the_compact_byte_boundary_while_earlier_slots_keep_their_exact_spelling() {
    let symbols = symbols(Off);
    let mut words = symbols.layer(&FrozenDictionary::empty());
    let prefix = vec![0x13; 65_535];
    let first = symbols.intern(&mut words, prefix.as_slice().into());
    assert!(matches!(
        &words.own,
        OwnedSuffix::Allocated(slots) if matches!(slots.boundaries, SlotBounds::Small(_))
    ));
    let second = symbols.reserve(&mut words, b"\0".as_slice().into());
    assert!(matches!(
        &words.own,
        OwnedSuffix::Allocated(slots) if matches!(slots.boundaries, SlotBounds::Full(_))
    ));
    let final_id = symbols.intern(&mut words, b"end".as_slice().into());
    let snapshot = symbols.freeze(words);
    assert_eq!(
        <&[u8]>::from(symbols.text(&snapshot, first)),
        prefix.as_slice()
    );
    assert_eq!(<&[u8]>::from(symbols.text(&snapshot, second)), b"\0");
    assert_eq!(
        symbols.find(&snapshot, b"\0".as_slice().into()),
        TextLookup::Missing
    );
    assert_eq!(
        symbols.find(&snapshot, b"end".as_slice().into()),
        TextLookup::Found(final_id)
    );
}

#[test]
fn untouched_layers_share_the_original_prefix_until_an_actual_write() {
    let symbols = symbols(Off);
    let original = vocabulary();
    let mut writer = symbols.layer(&original);
    assert!(matches!(writer.own, OwnedSuffix::Empty));
    assert_eq!(
        BodyMatch::from((&symbols.share(&writer), &original)),
        BodyMatch::Shared
    );
    assert!(matches!(writer.own, OwnedSuffix::Empty));
    let name = TextBytes::from(b"new private word".as_slice());
    let assigned = symbols.intern(&mut writer, name);
    assert!(matches!(writer.own, OwnedSuffix::Allocated(_)));
    assert_eq!(symbols.find(&writer, name), TextLookup::Found(assigned));
    assert_eq!(symbols.find(&original, name), TextLookup::Missing);
}

/// Compare visible dictionary values, independent of buffer capacity or snapshot identity.
impl PartialEq for FrozenDictionary {
    fn eq(&self, other: &Self) -> bool {
        let observer = symbols(Off);
        observer.snapshot_frozen(self) == observer.snapshot_frozen(other)
    }
}
impl PartialEq for Dictionary {
    fn eq(&self, other: &Self) -> bool {
        let observer = symbols(Off);
        self.base == other.base
            && self.next == other.next
            && observer.share(self) == observer.share(other)
    }
}

fn check(service: &impl InternServicePort) {
    let empty = FrozenDictionary::empty();
    let red = TextBytes::from(&b"red"[..]);
    let mut words = service.layer(&empty);
    assert_eq!(service.intern(&mut words, red), TextId::from(0));
    assert_eq!(service.reserve(&mut words, red), TextId::from(1));
    let ids = vec![TextId::from(0), TextId::from(2)];
    let mut assigned = TextIds::empty();
    assert_eq!(
        service.intern_all(
            &mut super::types::InternBatch {
                words: &mut words,
                ids: &mut assigned,
            },
            [Ok(b"red"), Ok(b"fox")],
        ),
        Ok::<(), u8>(())
    );
    assert_eq!(assigned.0.as_slice(), ids.as_slice());
    assert_eq!(
        service.intern_all(
            &mut super::types::InternBatch {
                words: &mut words,
                ids: &mut assigned,
            },
            [Err(9_u8), Ok(b"owe")],
        ),
        Err(9_u8)
    );
    assert_eq!(assigned.0.as_slice(), ids.as_slice());
    let snapshot = DictionarySnapshot {
        bytes: DictionaryBytes(b"redredfox".to_vec()),
        ends: vec![SlotEndOffset(3), SlotEndOffset(6), SlotEndOffset(9)],
        reserved: vec![1.into()],
    };
    let origin = vocabulary();
    let print = TextBytes::from(&b"print"[..]);
    assert_eq!(service.count(&origin), 5.into());
    assert_eq!(service.text(&origin, 3.into()), print);
    assert_eq!(service.find(&origin, print), TextLookup::Found(3.into()));
    let actual = service.share(&words);
    assert_eq!(service.snapshot_frozen(&actual), snapshot);
    assert_eq!(service.restore_frozen(snapshot.clone()), Ok(actual.clone()));
    let vacant = DictionarySnapshot {
        bytes: DictionaryBytes(vec![]),
        ends: vec![],
        reserved: vec![],
    };
    assert_eq!(
        service.restore_frozen(vacant),
        Ok(FrozenDictionary::empty())
    );
    let invalid = DictionarySnapshot {
        ends: vec![SlotEndOffset(20)],
        ..snapshot
    };
    assert_eq!(
        service.restore_frozen(invalid),
        Err(DictionaryRestoreFault::InvalidBoundaries)
    );
    assert_eq!(service.layer(&origin).next, 5.into());
    assert_eq!(service.seeded(&origin).next, 5.into());
    let mut worker = service.seeded(&origin);
    assert_eq!(service.base(&worker), &empty);
    assert_eq!(service.share(&worker), origin);
    assert_eq!(service.freeze(words), actual);
    let file = service.layer(&origin);
    assert_eq!(service.freeze(file), origin);
    let expected = Dictionary {
        base: FrozenDictionary::empty(),
        prefix: ReadPrefix::Base,
        own: OwnedSuffix::Empty,
        published: PublishedView::empty(),
        next: 0.into(),
    };
    assert_ne!(worker, expected);
    service.clear(&mut worker);
    assert_eq!(worker, expected);
}

#[test]
fn layers_retain_slots_and_validate_restored_snapshots() {
    let kit = Off;
    let history = crate::history::factory::new(kit);
    let lookup = crate::lookup::factory::new(kit, history);
    check(&super::factory::new(kit, lookup));
}

/// An alternative probe that recomputes membership through the public lookup contract.
#[derive(Clone)]
struct RecheckingReader<L> {
    inner: L,
    probes: Arc<AtomicUsize>,
    snapshots: Arc<AtomicUsize>,
}

impl<L: LookupServicePort> LookupServicePort for RecheckingReader<L> {
    fn count<'a>(&self, words: impl Into<DictionaryView<'a>>) -> TextCount {
        self.inner.count(words)
    }
    fn find<'a>(&self, words: impl Into<DictionaryView<'a>>, text: TextBytes<'_>) -> TextLookup {
        self.inner.find(words, text)
    }
    fn text<'a>(&self, words: impl Into<DictionaryView<'a>>, id: TextId) -> TextBytes<'a> {
        self.inner.text(words, id)
    }
}

impl<L: LookupServicePort + ProbeServicePort> ProbeServicePort for RecheckingReader<L> {
    fn publish_history(&self, part: HistoryPart<'_>) -> FragmentHistory {
        self.inner.publish_history(part)
    }

    fn probe(
        &self,
        words: DictionaryView<'_>,
        text: TextBytes<'_>,
        hash: SpellingHash,
    ) -> TextLookup {
        assert_eq!(hash, SpellingHash::from(text));
        let counter = match words.next {
            ViewCount::Live(_) => &self.probes,
            ViewCount::FromPrefix => &self.snapshots,
        };
        let _previous = counter.fetch_add(1, Ordering::Relaxed);
        self.inner.find(words, text)
    }
}

#[test]
fn writer_uses_injected_probe_for_misses_and_hits() {
    let kit = Off;
    let history = crate::history::factory::new(kit);
    let inner = crate::lookup::factory::new(kit, history);
    let probes = Arc::new(AtomicUsize::default());
    let snapshots = Arc::new(AtomicUsize::default());
    let reader = RecheckingReader {
        snapshots: Arc::clone(&snapshots),
        inner,
        probes: Arc::clone(&probes),
    };
    check(&super::factory::new(kit, reader));
    assert_eq!(probes.load(Ordering::Relaxed), 3);
    assert_eq!(snapshots.load(Ordering::Relaxed), 3);
}

/// Share the selected history policy across publication and lookup in this fixture.
pub(crate) fn symbols<I>(kit: I) -> impl InternServicePort<Instruments = I>
where
    I: Instruments,
{
    let history = crate::history::factory::new(kit.clone());
    let lookup = crate::lookup::factory::new(kit.clone(), history);
    crate::factory::new(kit, lookup)
}

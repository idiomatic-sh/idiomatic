//! Visibility, collision and traversal guarantees of the snapshot membership index.
use super::types::HashShift;
use crate::intern::{interface::Intern as _, service::share};
use crate::lookup::types::FrozenDictionary;
use crate::{Dictionaries as _, DictionaryFactory};

#[test]
fn forced_hash_collisions_check_bytes_and_hide_future_ids() {
    use super::service::UNBOUNDED;
    use super::service::add_to_page;
    use crate::lookup::service::historical_find;
    use crate::lookup::types::{
        HashedSlot, PageNode, SpellingHash, TextId, VisibleSlots, WriterFamily,
    };
    use std::sync::Arc;
    let mut simulated = empty_membership_history();
    let writer = WriterFamily::default();
    let collision = SpellingHash(0xfeed);
    let mut first_page = None;
    for ordinal in 1_u32..=32 {
        if let Some(root) = add_to_page(
            &simulated.members,
            UNBOUNDED,
            HashShift(0),
            writer,
            HashedSlot {
                hash: collision,
                id: TextId::from(ordinal),
            },
        ) {
            simulated.members = root;
        }
        let root = simulated.members.node.as_ref().unwrap();
        let first = first_page.get_or_insert_with(|| Arc::clone(root));
        assert_eq!(Arc::ptr_eq(root, first), ordinal <= 16);
        if let PageNode::Bucket(page) = root.as_ref() {
            assert_eq!(page.overflow.get().is_some(), ordinal > 8);
        }
        for number in 1..=ordinal {
            assert_eq!(
                historical_find(
                    &simulated,
                    number.to_le_bytes().as_slice().into(),
                    collision,
                    VisibleSlots(u64::from(ordinal) + 1)
                ),
                Some(TextId::from(number))
            );
            if number >= 7 {
                assert_eq!(
                    historical_find(
                        &simulated,
                        number.to_le_bytes().as_slice().into(),
                        collision,
                        VisibleSlots(7)
                    ),
                    None
                );
            }
        }
        assert_eq!(
            historical_find(
                &simulated,
                b"absent".as_slice().into(),
                collision,
                UNBOUNDED
            ),
            None
        );
    }
}

fn empty_membership_history() -> crate::lookup::types::FragmentHistory {
    use crate::lookup::types::{MembershipEdge, SymbolSnapshot};
    let mut worker =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    for ordinal in 0_u32..80 {
        let _id = worker.intern(ordinal.to_le_bytes().as_slice().into());
        drop(share(&worker));
    }
    let view = share(&worker);
    let SymbolSnapshot::Persistent { history, .. } = view.0.as_ref() else {
        panic!("fixture needs sealed ID ranges");
    };
    let mut simulated = history.clone();
    simulated.members = MembershipEdge::default();
    simulated
}

#[test]
fn hashes_differing_only_in_the_high_nibble_use_sixteen_branches() {
    use super::service::add_to_page;
    use super::service::{UNBOUNDED, branch_digit};
    use crate::lookup::service::historical_find;
    use crate::lookup::types::{HashedSlot, PageNode, SpellingHash, TextId, WriterFamily};

    let mut history = empty_membership_history();
    let writer = WriterFamily::default();
    let high_nibble = |number: u32| SpellingHash(u64::from((number - 1) % 16) << 60);
    for number in 1..=17 {
        if let Some(replacement) = add_to_page(
            &history.members,
            UNBOUNDED,
            HashShift(0),
            writer,
            HashedSlot {
                hash: high_nibble(number),
                id: TextId::from(number),
            },
        ) {
            history.members = replacement;
        }
    }
    for number in 1_u32..=17 {
        let hash = high_nibble(number);
        let mut edge = &history.members;
        for offset in (0..64).step_by(4) {
            let Some(PageNode::Branch(children)) = edge.node.as_deref() else {
                panic!("expected one branch for each hash nibble");
            };
            edge = &children[branch_digit(hash, HashShift(offset)).0];
        }
        assert!(matches!(edge.node.as_deref(), Some(PageNode::Bucket(_))));
        assert_eq!(
            historical_find(
                &history,
                number.to_le_bytes().as_slice().into(),
                hash,
                UNBOUNDED
            ),
            Some(TextId::from(number))
        );
    }
}

/// All versions of a collision chain share their older IDs. A fork cuts off future IDs before reuse.
#[test]
fn collision_prefixes_share_storage_across_a_different_hash_and_reused_ids() {
    use super::service::UNBOUNDED;
    use super::service::add_to_page;
    use crate::lookup::service::historical_find;
    use crate::lookup::types::{
        HashedSlot, MembershipEdge, PageNode, SpellingHash, TextId, VisibleSlots, WriterFamily,
    };
    use std::sync::Arc;
    let writer = WriterFamily::default();
    let collision = SpellingHash(0x3300);
    let mut root = MembershipEdge::default();
    let mut versions = Vec::new();
    // Force out-of-order IDs within the original packed segment. A cap must filter every ID.
    let mut insertion_order: Vec<_> = (1_u32..=2048).collect();
    insertion_order.swap(17, 40);
    for (index, number) in insertion_order.into_iter().enumerate() {
        let prior = root.node.clone();
        if let Some(replacement) = add_to_page(
            &root,
            UNBOUNDED,
            HashShift(0),
            writer,
            HashedSlot {
                hash: collision,
                id: TextId::from(number),
            },
        ) {
            root = replacement;
        }
        if index >= 17 {
            let (
                Some(PageNode::Collision { ids: old, .. }),
                Some(PageNode::Collision { ids: new, .. }),
            ) = (prior.as_deref(), root.node.as_deref())
            else {
                panic!("full-hash collision nodes");
            };
            assert!(
                Arc::ptr_eq(old, new.older.as_ref().unwrap()),
                "one new record must retain the preceding group"
            );
        }
        versions.push(root.clone());
    }
    let mut fork = root.clone();
    fork.ceiling = VisibleSlots(20);
    let fresh = WriterFamily::default();
    let different = SpellingHash(collision.0 ^ (1_u64 << 60));
    for (number, hash) in [(20, different), (21, collision)] {
        if let Some(replacement) = add_to_page(
            &fork,
            UNBOUNDED,
            HashShift(0),
            fresh,
            HashedSlot {
                hash,
                id: TextId::from(number),
            },
        ) {
            fork = replacement;
        }
    }
    let mut hist = empty_membership_history();
    hist.members = fork;
    let lookup = |number: u32, hash| {
        historical_find(
            &hist,
            number.to_le_bytes().as_slice().into(),
            hash,
            UNBOUNDED,
        )
    };
    assert_eq!(lookup(19, collision), Some(TextId::from(19)));
    assert_eq!(lookup(20, collision), None);
    assert_eq!(lookup(21, collision), Some(TextId::from(21)));
    assert_eq!(lookup(20, different), Some(TextId::from(20)));
    assert_eq!(lookup(22, collision), None);
    assert_eq!(lookup(41, collision), None);
}

#[test]
fn dropping_a_long_collision_history_fits_on_a_small_stack() {
    use crate::lookup::types::{CollisionId, TextId};
    use std::sync::Arc;
    std::thread::Builder::new()
        .stack_size(64 * 1024)
        .spawn(|| {
            let mut head = None;
            for ordinal in 0..65_536 {
                head = Some(Arc::new(CollisionId {
                    id: TextId::from(ordinal),
                    older: head,
                    older_limit: super::service::UNBOUNDED,
                }));
            }
            assert!(
                format!("{:?}", head.as_ref().unwrap()).len() < 64,
                "debug is bounded, too"
            );
            drop(head);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn concurrent_workers_and_clears_share_a_sealed_multiword_tail() {
    use crate::lookup::types::{SymbolSnapshot, TailPublication};
    use std::sync::{Arc, Barrier};

    use crate::intern::service::{clear, freeze};
    use crate::lookup::{interface::Lookup as _, types::TextLookup};

    let mut owner = DictionaryFactory::new(instrumentation::Off).layer(&two_packed_segments());
    for ordinal in 0_u32..512 {
        let _id = owner.intern(ordinal.to_le_bytes().as_slice().into());
    }
    let reserved = owner.reserve(b"reserved on parent".as_slice().into());
    let parent = freeze(owner);
    let SymbolSnapshot::Persistent {
        publication: TailPublication::Shared(cache),
        ..
    } = parent.0.as_ref()
    else {
        panic!("multiword parent must defer indexing until first edited child publication");
    };
    assert!(cache.get().is_none());
    let gate = Barrier::new(8);
    let owners = std::sync::atomic::AtomicUsize::default();
    std::thread::scope(|scope| {
        for branch in 0_u32..8 {
            let parent = &parent;
            let gate = &gate;
            let owners = &owners;
            let _worker = scope.spawn(move || {
                let private = (9_000 + branch).to_le_bytes();
                let mut worker = DictionaryFactory::new(instrumentation::Off).layer(parent);
                let _arrival = gate.wait();
                for _round in 0_u8..4 {
                    let id = worker.intern(private.as_slice().into());
                    let view = share(&worker);
                    let SymbolSnapshot::Persistent { history, .. } = view.0.as_ref() else {
                        panic!("edited child has a retained history");
                    };
                    let cached = cache.get().unwrap();
                    assert!(Arc::ptr_eq(
                        history.members.node.as_ref().unwrap(),
                        cached.members.node.as_ref().unwrap()
                    ));
                    assert!(cached.family.is_none());
                    if history.family.is_some() {
                        let _previous = owners.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    } else {
                        assert_eq!(history.members.ceiling.0, u64::from(parent.count()));
                    }
                    assert_eq!(view.find(private.as_slice().into()), TextLookup::Found(id));
                    assert_eq!(
                        view.find(b"reserved on parent".as_slice().into()),
                        TextLookup::Missing
                    );
                    assert_eq!(<&[u8]>::from(view.text(reserved)), b"reserved on parent");
                    let _next = worker.intern(b"second private word".as_slice().into());
                    let child = share(&worker);
                    for other in 0_u32..8 {
                        if other != branch {
                            assert_eq!(
                                child.find((9_000 + other).to_le_bytes().as_slice().into()),
                                TextLookup::Missing
                            );
                        }
                    }
                    clear(&mut worker);
                    assert_eq!(worker.find(private.as_slice().into()), TextLookup::Missing);
                }
            });
        }
    });
    assert_eq!(owners.into_inner(), 1);
}

#[test]
fn delayed_sibling_keeps_its_own_words_at_reused_ids() {
    use crate::intern::service::freeze;
    use crate::lookup::{interface::Lookup as _, types::TextLookup};

    let mut builder = DictionaryFactory::new(instrumentation::Off).layer(&two_packed_segments());
    for number in 0_u32..64 {
        let _id = builder.intern(number.to_le_bytes().as_slice().into());
    }
    let parent = freeze(builder);
    let mut first = DictionaryFactory::new(instrumentation::Off).layer(&parent);
    for number in 64_u32..320 {
        let _id = first.intern(number.to_le_bytes().as_slice().into());
        let _published = share(&first);
    }
    let first = freeze(first);
    let mut late = DictionaryFactory::new(instrumentation::Off).layer(&parent);
    for number in 64_u32..320 {
        let first_word = number.to_le_bytes();
        let late_word = (number + 512).to_le_bytes();
        let id = late.intern(late_word.as_slice().into());
        let view = share(&late);
        assert_eq!(<&[u8]>::from(first.text(id)), first_word);
        assert_eq!(<&[u8]>::from(view.text(id)), late_word);
        assert_eq!(
            view.find(late_word.as_slice().into()),
            TextLookup::Found(id)
        );
        assert_eq!(view.find(first_word.as_slice().into()), TextLookup::Missing);
        assert_eq!(first.find(late_word.as_slice().into()), TextLookup::Missing);
        assert_eq!(
            parent.find(first_word.as_slice().into()),
            TextLookup::Missing
        );
    }
}

#[test]
fn a_late_siblings_reserved_spelling_cannot_inherit_an_ordinary_entry_at_the_same_id() {
    use crate::intern::service::freeze;
    use crate::lookup::{interface::Lookup as _, types::TextLookup};

    let mut seed = DictionaryFactory::new(instrumentation::Off).layer(&two_packed_segments());
    let _one = seed.intern(b"one".as_slice().into());
    let _two = seed.intern(b"two".as_slice().into());
    let parent = freeze(seed);
    let spelling = b"private".as_slice();
    let mut first = DictionaryFactory::new(instrumentation::Off).layer(&parent);
    let ordinary = first.intern(spelling.into());
    let _first_view = share(&first);
    let _first_next = first.intern(b"first next".as_slice().into());
    let indexed = freeze(first);
    let mut late = DictionaryFactory::new(instrumentation::Off).layer(&parent);
    let reserved = late.reserve(spelling.into());
    let _late_view = share(&late);
    let _late_next = late.intern(b"late next".as_slice().into());
    let view = freeze(late);
    assert_eq!(ordinary, reserved);
    assert_eq!(indexed.find(spelling.into()), TextLookup::Found(ordinary));
    assert_eq!(<&[u8]>::from(view.text(reserved)), spelling);
    assert_eq!(view.find(spelling.into()), TextLookup::Missing);
}

/// Start these tests beyond the bounded pair so each exercises a fragmented multiword parent.
fn two_packed_segments() -> FrozenDictionary {
    use crate::intern::service::freeze;
    let mut first =
        DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let _first_id = first.intern(b"root".as_slice().into());
    let mut second = DictionaryFactory::new(instrumentation::Off).layer(&freeze(first));
    let _left = second.intern(b"pair left".as_slice().into());
    let _right = second.intern(b"pair right".as_slice().into());
    freeze(second)
}

#[test]
fn repeated_share_publishes_the_history_once_and_keeps_the_parent_isolated() {
    use crate::{Lookup as _, TextLookup};
    let recorder = instrumentation::recording::Recorder::default();
    let mut words = DictionaryFactory::new(recorder.clone()).layer(&two_packed_segments());
    let first = words.intern(b"old-tail-first".as_slice().into());
    let second = words.intern(b"old-tail-second".as_slice().into());
    let parent = words.share();
    let newest = words.intern(b"newest-entry".as_slice().into());
    for _ in 0_u8..2 {
        let child = words.share();
        assert_eq!(
            child.find(b"old-tail-first".as_slice().into()),
            TextLookup::Found(first)
        );
        assert_eq!(
            child.find(b"old-tail-second".as_slice().into()),
            TextLookup::Found(second)
        );
        assert_eq!(
            child.find(b"newest-entry".as_slice().into()),
            TextLookup::Found(newest)
        );
        assert_eq!(
            parent.find(b"newest-entry".as_slice().into()),
            TextLookup::Missing
        );
    }
    let snapshot = recorder.snapshot().expect("closed spans");
    assert_eq!(
        snapshot.threads[&std::thread::current().id()].points["symbols.history.publish"].calls,
        1
    );
}

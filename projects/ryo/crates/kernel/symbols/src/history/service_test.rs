//! Visibility, collision and traversal guarantees of the snapshot membership index.
use super::interface::HistoryServicePort;
use super::service;
use super::service::UNBOUNDED;
use super::types::{EdgeUpdate, HashShift, HistoryPart, HistoryParts, WriterLine};
use crate::intern::interface::InternServicePort as _;
use crate::intern::types::OwnedSuffix;
use crate::lookup::interface::LookupServicePort as _;
use crate::lookup::types::{
    ActiveFamily, CollisionId, CollisionLink, EdgeTarget, FragmentHistory as LookupFragmentHistory,
    HashedSlot, HistoryCoverage, MembershipEdge, PageNode, SpellingHash, SymbolSnapshot,
    TailPublication, TextBytes, TextId, TextLookup, VisibleSlots, WriterFamily,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier};
use std::thread::Builder;

use crate::lookup::types::FrozenDictionary;

#[test]
fn forced_hash_collisions_check_bytes_and_hide_future_ids() {
    let history_index = super::factory::new(Off);
    let mut simulated = empty_membership_history();
    let writer = WriterFamily::fresh();
    let collision = SpellingHash(0xfeed);
    let mut first_page = None;
    for ordinal in 1_u32..=32 {
        if let EdgeUpdate::Replaced(root) = service::insert_for_test(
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
        let EdgeTarget::Node(root) = &simulated.members.node else {
            panic!("expected populated root node");
        };
        let first = first_page.get_or_insert_with(|| Arc::clone(root));
        assert_eq!(Arc::ptr_eq(root, first), ordinal <= 16);
        if let PageNode::Bucket(page) = root.as_ref() {
            assert_eq!(page.overflow.get().is_some(), ordinal > 8);
        }
        for number in 1..=ordinal {
            assert_eq!(
                history_index.historical_find(
                    &simulated,
                    number.to_le_bytes().as_slice().into(),
                    collision,
                    VisibleSlots(u64::from(ordinal) + 1)
                ),
                TextLookup::Found(TextId::from(number))
            );
            if number >= 7 {
                assert_eq!(
                    history_index.historical_find(
                        &simulated,
                        number.to_le_bytes().as_slice().into(),
                        collision,
                        VisibleSlots(7)
                    ),
                    TextLookup::Missing
                );
            }
        }
        assert_eq!(
            history_index.historical_find(
                &simulated,
                b"absent".as_slice().into(),
                collision,
                UNBOUNDED
            ),
            TextLookup::Missing
        );
    }
}

fn empty_membership_history() -> LookupFragmentHistory {
    let symbols = crate::intern::service_test::symbols(Off);
    let mut worker = symbols.layer(&FrozenDictionary::empty());
    for ordinal in 0_u32..80 {
        let _id = symbols.intern(&mut worker, ordinal.to_le_bytes().as_slice().into());
        drop(symbols.share(&worker));
    }
    let view = symbols.share(&worker);
    let SymbolSnapshot::Persistent { history, .. } = view.0.as_ref() else {
        panic!("fixture needs sealed ID ranges");
    };
    let mut simulated = history.clone();
    simulated.members = MembershipEdge::empty();
    simulated
}

#[test]
fn hashes_differing_only_in_the_high_nibble_use_sixteen_branches() {
    let history_index = super::factory::new(Off);
    let mut history = empty_membership_history();
    let writer = WriterFamily::fresh();
    let high_nibble = |number: u32| SpellingHash(u64::from((number - 1) % 16) << 60);
    for number in 1..=17 {
        if let EdgeUpdate::Replaced(replacement) = service::insert_for_test(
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
        for offset in (0_u32..64).step_by(4) {
            let EdgeTarget::Node(node) = &edge.node else {
                panic!("expected one branch for each hash nibble");
            };
            let PageNode::Branch(children) = node.as_ref() else {
                panic!("expected one branch for each hash nibble");
            };
            edge = &children[usize::from((hash.0 >> offset).to_le_bytes()[0] & 15)];
        }
        assert!(matches!(
            &edge.node,
            EdgeTarget::Node(node) if matches!(node.as_ref(), PageNode::Bucket(_))
        ));
        assert_eq!(
            history_index.historical_find(
                &history,
                number.to_le_bytes().as_slice().into(),
                hash,
                UNBOUNDED
            ),
            TextLookup::Found(TextId::from(number))
        );
    }
}

/// All versions of a collision chain share their older IDs. A fork cuts off future IDs before reuse.
#[test]
fn collision_prefixes_share_storage_across_a_different_hash_and_reused_ids() {
    let history_index = super::factory::new(Off);
    let writer = WriterFamily::fresh();
    let collision = SpellingHash(0x3300);
    let mut root = MembershipEdge::empty();
    let mut versions = Vec::new();
    // Force out-of-order IDs within the original packed segment. A cap must filter every ID.
    let mut insertion_order: Vec<_> = (1_u32..=2048).collect();
    insertion_order.swap(17, 40);
    for (index, number) in insertion_order.into_iter().enumerate() {
        let prior = root.node.clone();
        if let EdgeUpdate::Replaced(replacement) = service::insert_for_test(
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
            let (EdgeTarget::Node(old_node), EdgeTarget::Node(new_node)) = (&prior, &root.node)
            else {
                panic!("full-hash collision nodes");
            };
            let (PageNode::Collision { ids: old, .. }, PageNode::Collision { ids: new, .. }) =
                (old_node.as_ref(), new_node.as_ref())
            else {
                panic!("full-hash collision nodes");
            };
            let CollisionLink::Older(new_older) = &new.older else {
                panic!("expected older collision link");
            };
            assert!(
                Arc::ptr_eq(old, new_older),
                "one new record must retain the preceding group"
            );
        }
        versions.push(root.clone());
    }
    let mut fork = root.clone();
    fork.ceiling = VisibleSlots(20);
    let fresh = WriterFamily::fresh();
    let different = SpellingHash(collision.0 ^ (1_u64 << 60));
    for (number, hash) in [(20, different), (21, collision)] {
        if let EdgeUpdate::Replaced(replacement) = service::insert_for_test(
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
        history_index.historical_find(
            &hist,
            number.to_le_bytes().as_slice().into(),
            hash,
            UNBOUNDED,
        )
    };
    assert_eq!(lookup(19, collision), TextLookup::Found(TextId::from(19)));
    assert_eq!(lookup(20, collision), TextLookup::Missing);
    assert_eq!(lookup(21, collision), TextLookup::Found(TextId::from(21)));
    assert_eq!(lookup(20, different), TextLookup::Found(TextId::from(20)));
    assert_eq!(lookup(22, collision), TextLookup::Missing);
    assert_eq!(lookup(41, collision), TextLookup::Missing);
}

#[test]
fn dropping_a_long_collision_history_fits_on_a_small_stack() {
    Builder::new()
        .stack_size(64 * 1024)
        .spawn(|| {
            let mut head = CollisionLink::End;
            for ordinal in 0..65_536 {
                head = CollisionLink::Older(Arc::new(CollisionId {
                    id: TextId::from(ordinal),
                    older: head,
                    older_limit: UNBOUNDED,
                }));
            }
            let CollisionLink::Older(top) = &head else {
                panic!("non-empty collision list");
            };
            assert!(format!("{top:?}").len() < 64, "debug is bounded, too");
            drop(head);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn concurrent_workers_and_clears_share_a_sealed_multiword_tail() {
    let symbols = crate::intern::service_test::symbols(Off);

    let mut owner = symbols.layer(&two_packed_segments());
    for ordinal in 0_u32..512 {
        let _id = symbols.intern(&mut owner, ordinal.to_le_bytes().as_slice().into());
    }
    let reserved = symbols.reserve(&mut owner, b"reserved on parent".as_slice().into());
    let parent = symbols.freeze(owner);
    let SymbolSnapshot::Persistent {
        publication: TailPublication::Shared(cache),
        ..
    } = parent.0.as_ref()
    else {
        panic!("multiword parent must defer indexing until first edited child publication");
    };
    assert!(cache.get().is_none());
    let gate = Barrier::new(8);
    let owners = AtomicUsize::default();
    std::thread::scope(|scope| {
        for branch in 0_u32..8 {
            let parent = &parent;
            let gate = &gate;
            let owners = &owners;
            let symbols = &symbols;
            let _worker = scope.spawn(move || {
                let private = (9_000 + branch).to_le_bytes();
                let mut worker = symbols.layer(parent);
                let _arrival = gate.wait();
                for _round in 0_u8..4 {
                    let id = symbols.intern(&mut worker, private.as_slice().into());
                    let view = symbols.share(&worker);
                    let SymbolSnapshot::Persistent { history, .. } = view.0.as_ref() else {
                        panic!("edited child has a retained history");
                    };
                    let cached = cache.get().unwrap();
                    let (EdgeTarget::Node(hist_node), EdgeTarget::Node(cached_node)) =
                        (&history.members.node, &cached.members.node)
                    else {
                        panic!("expected shared page root");
                    };
                    assert!(Arc::ptr_eq(hist_node, cached_node));
                    assert_eq!(cached.family, ActiveFamily::Sealed);
                    if matches!(history.family, ActiveFamily::Owned(_)) {
                        let _previous = owners.fetch_add(1, Ordering::Relaxed);
                    } else {
                        assert_eq!(history.members.ceiling.0, u64::from(symbols.count(parent)));
                    }
                    assert_eq!(
                        symbols.find(&view, private.as_slice().into()),
                        TextLookup::Found(id)
                    );
                    assert_eq!(
                        symbols.find(&view, b"reserved on parent".as_slice().into()),
                        TextLookup::Missing
                    );
                    assert_eq!(
                        <&[u8]>::from(symbols.text(&view, reserved)),
                        b"reserved on parent"
                    );
                    let _next =
                        symbols.intern(&mut worker, b"second private word".as_slice().into());
                    let child = symbols.share(&worker);
                    for other in 0_u32..8 {
                        if other != branch {
                            assert_eq!(
                                symbols
                                    .find(&child, (9_000 + other).to_le_bytes().as_slice().into()),
                                TextLookup::Missing
                            );
                        }
                    }
                    symbols.clear(&mut worker);
                    assert_eq!(
                        symbols.find(&worker, private.as_slice().into()),
                        TextLookup::Missing
                    );
                }
            });
        }
    });
    assert_eq!(owners.into_inner(), 1);
}

#[test]
fn delayed_sibling_keeps_its_own_words_at_reused_ids() {
    let symbols = crate::intern::service_test::symbols(Off);

    let mut builder = symbols.layer(&two_packed_segments());
    for number in 0_u32..64 {
        let _id = symbols.intern(&mut builder, number.to_le_bytes().as_slice().into());
    }
    let parent = symbols.freeze(builder);
    let mut first = symbols.layer(&parent);
    for number in 64_u32..320 {
        let _id = symbols.intern(&mut first, number.to_le_bytes().as_slice().into());
        let _published = symbols.share(&first);
    }
    let first = symbols.freeze(first);
    let mut late = symbols.layer(&parent);
    for number in 64_u32..320 {
        let first_word = number.to_le_bytes();
        let late_word = (number + 512).to_le_bytes();
        let id = symbols.intern(&mut late, late_word.as_slice().into());
        let view = symbols.share(&late);
        assert_eq!(<&[u8]>::from(symbols.text(&first, id)), first_word);
        assert_eq!(<&[u8]>::from(symbols.text(&view, id)), late_word);
        assert_eq!(
            symbols.find(&view, late_word.as_slice().into()),
            TextLookup::Found(id)
        );
        assert_eq!(
            symbols.find(&view, first_word.as_slice().into()),
            TextLookup::Missing
        );
        assert_eq!(
            symbols.find(&first, late_word.as_slice().into()),
            TextLookup::Missing
        );
        assert_eq!(
            symbols.find(&parent, first_word.as_slice().into()),
            TextLookup::Missing
        );
    }
}

#[test]
fn a_late_siblings_reserved_spelling_cannot_inherit_an_ordinary_entry_at_the_same_id() {
    let symbols = crate::intern::service_test::symbols(Off);

    let mut seed = symbols.layer(&two_packed_segments());
    let _one = symbols.intern(&mut seed, b"one".as_slice().into());
    let _two = symbols.intern(&mut seed, b"two".as_slice().into());
    let parent = symbols.freeze(seed);
    let spelling = b"private".as_slice();
    let mut first = symbols.layer(&parent);
    let ordinary = symbols.intern(&mut first, spelling.into());
    let _first_view = symbols.share(&first);
    let _first_next = symbols.intern(&mut first, b"first next".as_slice().into());
    let indexed = symbols.freeze(first);
    let mut late = symbols.layer(&parent);
    let reserved = symbols.reserve(&mut late, spelling.into());
    let _late_view = symbols.share(&late);
    let _late_next = symbols.intern(&mut late, b"late next".as_slice().into());
    let view = symbols.freeze(late);
    assert_eq!(ordinary, reserved);
    assert_eq!(
        symbols.find(&indexed, spelling.into()),
        TextLookup::Found(ordinary)
    );
    assert_eq!(<&[u8]>::from(symbols.text(&view, reserved)), spelling);
    assert_eq!(symbols.find(&view, spelling.into()), TextLookup::Missing);
}

/// Start these tests beyond the bounded pair so each exercises a fragmented multiword parent.
fn two_packed_segments() -> FrozenDictionary {
    let symbols = crate::intern::service_test::symbols(Off);

    let mut first = symbols.layer(&FrozenDictionary::empty());
    let _first_id = symbols.intern(&mut first, b"root".as_slice().into());
    let mut second = symbols.layer(&symbols.freeze(first));
    let _left = symbols.intern(&mut second, b"pair left".as_slice().into());
    let _right = symbols.intern(&mut second, b"pair right".as_slice().into());
    symbols.freeze(second)
}

#[test]
fn repeated_share_publishes_the_history_once_and_keeps_the_parent_isolated() {
    let recorder = Recorder::default();
    let symbols = crate::intern::service_test::symbols(recorder.clone());
    let mut words = symbols.layer(&two_packed_segments());
    let first = symbols.intern(&mut words, b"old-tail-first".as_slice().into());
    let second = symbols.intern(&mut words, b"old-tail-second".as_slice().into());
    let parent = symbols.share(&words);
    let newest = symbols.intern(&mut words, b"newest-entry".as_slice().into());
    for _ in 0_u8..2 {
        let child = symbols.share(&words);
        assert_eq!(
            symbols.find(&child, b"old-tail-first".as_slice().into()),
            TextLookup::Found(first)
        );
        assert_eq!(
            symbols.find(&child, b"old-tail-second".as_slice().into()),
            TextLookup::Found(second)
        );
        assert_eq!(
            symbols.find(&child, b"newest-entry".as_slice().into()),
            TextLookup::Found(newest)
        );
        assert_eq!(
            symbols.find(&parent, b"newest-entry".as_slice().into()),
            TextLookup::Missing
        );
    }
    let snapshot = recorder.snapshot().expect("closed spans");
    assert_eq!(
        snapshot.threads[&std::thread::current().id()].points["symbols.history.publish"].calls,
        1
    );
}

fn check(service: &impl HistoryServicePort) {
    let symbols = crate::intern::service_test::symbols(Off);
    let mut words = symbols.layer(&FrozenDictionary::empty());
    let old = TextBytes::from(&b"old"[..]);
    let _id = symbols.intern(&mut words, old);
    let OwnedSuffix::Allocated(tail) = &words.own else {
        panic!("packed tail");
    };
    let prior = LookupFragmentHistory::empty();
    assert_eq!(
        service
            .publish_history(HistoryPart {
                prior: &prior,
                tail,
                line: WriterLine::Continue
            })
            .members
            .ceiling,
        VisibleSlots(1 << 32)
    );
    let history = service.publish_history(HistoryPart {
        prior: &prior,
        tail,
        line: WriterLine::Fork,
    });
    assert_eq!(TextBytes::from(&history[TextId::from(0)]), old);
    let mut entries = HistoryParts::from(&history).flatten();
    assert_eq!(entries.next(), Some((TextId::from(0), old)));
    assert_eq!(entries.next(), None);
    assert_eq!(
        service.historical_find(&history, old, SpellingHash::from(old), VisibleSlots(1)),
        TextLookup::Found(TextId::from(0))
    );
    assert_eq!(
        service.historical_find(&history, old, SpellingHash::from(old), VisibleSlots(0)),
        TextLookup::Missing
    );
}
#[test]
fn publishing_retains_the_spelling_but_respects_branch_visibility() {
    check(&super::factory::new(Off));
}

#[test]
fn the_first_indexed_publication_restores_segment_only_membership() {
    let symbols = crate::intern::service_test::symbols(Off);
    let mut base = FrozenDictionary::empty();
    let mut history = LookupFragmentHistory::empty();
    let index = super::factory::new(Off);
    for id in 0_u32..20 {
        let mut words = symbols.layer(&base);
        let slot = symbols.intern(&mut words, id.to_le_bytes().as_slice().into());
        assert_eq!(slot, id.into());
        let OwnedSuffix::Allocated(tail) = &words.own else {
            panic!("new spelling block");
        };
        let part = HistoryPart {
            prior: &history,
            tail,
            line: WriterLine::Fork,
        };
        history = if id == 19 {
            index.publish_history(part)
        } else {
            part.into()
        };
        base = symbols.freeze(words);
    }
    assert!(matches!(history.coverage, HistoryCoverage::Indexed));
    for id in 0_u32..20 {
        let bytes = id.to_le_bytes();
        let word = TextBytes::from(bytes.as_slice());
        let hash = SpellingHash::from(word);
        let limit = u64::from(id);
        assert_eq!(
            index.historical_find(&history, word, hash, VisibleSlots(limit)),
            TextLookup::Missing
        );
        assert_eq!(
            index.historical_find(&history, word, hash, VisibleSlots(limit + 1)),
            TextLookup::Found(id.into())
        );
    }
}

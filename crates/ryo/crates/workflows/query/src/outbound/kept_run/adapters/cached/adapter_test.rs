//! Contract, capping, error-propagation, and instrumentation proofs for [`KeptRunCachedAdapter`].

use super::adapter::KeptRunCachedAdapter;
use crate::outbound::cache::constants::MAX_KEPT_SCOPES;
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::factory::memory as memory_cache;
use crate::outbound::cache::fixtures::fake::{CacheFake, NoopInstruments};
use crate::outbound::cache::interface::CachePort as _;
use crate::outbound::cache::types::{CacheDirectory, CacheFailure, KeptKey, KeptRecord, KeptScope};
use crate::outbound::kept_run::factory::cached as cached_factory;
use crate::outbound::kept_run::fixtures::contract::{check, check_retaining};
use crate::outbound::kept_run::interface::{KeptCall as _, KeptRunPort as _};
use crate::outbound::kept_run::types::{KeptLookup, KeptRunPoint, ScopeChange, ScopeIndex};
use instrumentation::PointName;
use instrumentation::recording::Recorder;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[test]
fn passes_contract_and_retaining_suite() {
    let adapter = KeptRunCachedAdapter::new(CacheFake::new(), NoopInstruments);
    check(&adapter);

    let built = cached_factory(memory_cache(NoopInstruments), NoopInstruments);
    check_retaining(&built);
}

#[test]
fn skips_store_keep_when_no_changes_and_caps_nine_changes_to_eight() {
    let fake = CacheFake::new();
    let recorder = Recorder::default();
    let adapter = KeptRunCachedAdapter::new(fake.clone(), recorder.clone());

    let empty_call = adapter.lookup().expect("lookup succeeds");
    adapter
        .keep(empty_call, |_changes| {})
        .expect("empty keep succeeds");
    assert_eq!(
        fake.keep_calls(),
        0_usize,
        "no changes must skip store keep"
    );

    let call = adapter.lookup().expect("second lookup succeeds");
    adapter
        .keep(call, |changes| {
            for seed in 0_u8..9_u8 {
                changes.push(ScopeChange {
                    index: ScopeIndex::from(usize::from(seed)),
                    key: KeptKey([seed; 16]),
                    scope: KeptScope {
                        whole: KeptRecord::from(vec![seed]),
                        files: BTreeMap::new(),
                    },
                });
            }
        })
        .expect("capped keep succeeds");
    assert_eq!(fake.keep_calls(), 1_usize);

    let after = adapter.lookup().expect("third lookup succeeds");
    assert_eq!(after.find(&KeptKey([0_u8; 16])), KeptLookup::Miss);
    assert_eq!(
        after.find(&KeptKey([8_u8; 16])),
        KeptLookup::Hit(KeptRecord::from(vec![8_u8]))
    );
    assert_eq!(
        fake.read().expect("fake read succeeds").scopes.len(),
        MAX_KEPT_SCOPES
    );

    let snapshot = recorder.snapshot().expect("snapshot succeeds");
    let has_point = |point: KeptRunPoint| {
        let name: &str = PointName::from(point).into();
        snapshot
            .threads
            .values()
            .any(|thread| thread.points.contains_key(name))
    };
    assert!(has_point(KeptRunPoint::Lookup));
    assert!(has_point(KeptRunPoint::Keep));
}

#[test]
fn propagates_cache_read_and_keep_errors() {
    let dir = CacheDirectory(PathBuf::from("kept-run-err"));
    let read_fail = KeptRunCachedAdapter::new(
        CacheFake::failing_read(CacheError::Unreadable {
            directory: dir.clone(),
            reason: CacheFailure::from("read denied"),
        }),
        NoopInstruments,
    );
    assert!(matches!(
        read_fail.lookup(),
        Err(CacheError::Unreadable { .. })
    ));

    let write_fail = KeptRunCachedAdapter::new(
        CacheFake::failing_keep(CacheError::Unwritable {
            directory: dir,
            reason: CacheFailure::from("write denied"),
        }),
        NoopInstruments,
    );
    let call = write_fail.lookup().expect("lookup succeeds");
    let err = write_fail
        .keep(call, |changes| {
            changes.push(ScopeChange {
                index: ScopeIndex::from(0_usize),
                key: KeptKey([1_u8; 16]),
                scope: KeptScope::default(),
            });
        })
        .expect_err("keep propagates CacheError::Unwritable");
    assert!(matches!(err, CacheError::Unwritable { .. }));
}

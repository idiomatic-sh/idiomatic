//! Contract, cap-enforcement, and concurrency proofs for [`CacheMemoryAdapter`].

use super::adapter::CacheMemoryAdapter;
use super::constants::KEPT_SCOPES;
use super::types::KeptScopes;
use crate::outbound::cache::factory::memory as memory_factory;
use crate::outbound::cache::fixtures::contract::{check, check_retaining};
use crate::outbound::cache::fixtures::fake::NoopInstruments;
use crate::outbound::cache::interface::CachePort as _;
use crate::outbound::cache::types::{Kept, KeptEntry, KeptKey, KeptRecord, KeptScope};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Builds a scope entry keyed by `seed`.
fn entry(seed: u8) -> KeptEntry {
    KeptEntry {
        key: KeptKey([seed; 16]),
        scope: KeptScope {
            whole: KeptRecord::from(vec![seed]),
            files: BTreeMap::new(),
        },
    }
}

#[test]
fn passes_contract_and_retaining_suite() {
    let adapter = CacheMemoryAdapter::new(NoopInstruments);
    check(&adapter);
    let built = memory_factory(NoopInstruments);
    check_retaining(&built);
}

#[test]
fn enforces_kept_scopes_bound_and_concurrent_updates() {
    let empty_backing = KeptScopes::default();
    assert!(
        empty_backing
            .inner
            .lock()
            .expect("unlocked default KeptScopes")
            .is_empty()
    );

    let adapter = Arc::new(CacheMemoryAdapter::new(NoopInstruments));
    let total_batches = u8::try_from(KEPT_SCOPES + 4_usize).expect("fits in u8");
    std::thread::scope(|scope| {
        for seed in 0_u8..total_batches {
            let shared = Arc::clone(&adapter);
            let _handle = scope.spawn(move || {
                shared
                    .keep(&Kept {
                        scopes: vec![entry(seed)],
                    })
                    .expect("concurrent keep succeeds");
            });
        }
    });

    let snapshot = adapter.read().expect("read succeeds");
    assert_eq!(snapshot.scopes.len(), KEPT_SCOPES);
}

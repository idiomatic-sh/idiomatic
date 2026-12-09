//! Shared behavioral contract every `cache` adapter and fake must pass.

use super::super::constants::MAX_KEPT_SCOPES;
use super::super::interface::CachePort;
use super::super::types::{Kept, KeptEntry, KeptKey, KeptRecord, KeptScope};
use std::collections::BTreeMap;

/// Verifies the baseline `CachePort` contract honored by every store (retaining or discard).
pub(crate) fn check(adapter: &impl CachePort) {
    let initial = adapter.read().expect("fresh store read succeeds");
    assert!(
        initial.scopes.is_empty(),
        "fresh store must answer empty Kept"
    );

    let mut files = BTreeMap::new();
    let _prev = files.insert(KeptKey([2_u8; 16]), KeptRecord::from(vec![10_u8, 20_u8]));
    let entry = KeptEntry {
        key: KeptKey([1_u8; 16]),
        scope: KeptScope {
            whole: KeptRecord::from(vec![1_u8, 2_u8, 3_u8]),
            files,
        },
    };
    let updates = Kept {
        scopes: vec![entry.clone()],
    };
    adapter.keep(&updates).expect("keep succeeds");

    let after = adapter.read().expect("read after keep succeeds");
    assert!(
        after.scopes.len() <= MAX_KEPT_SCOPES,
        "retained scopes must never exceed MAX_KEPT_SCOPES"
    );
    if !after.scopes.is_empty() {
        assert_eq!(after.scopes, vec![entry]);
    }

    adapter
        .keep(&Kept::default())
        .expect("empty update keep succeeds");
}

/// Verifies retention, update-order replacement, and 8-scope eviction for retaining stores.
pub(crate) fn check_retaining(adapter: &impl CachePort) {
    let first_key = KeptKey([11_u8; 16]);
    let second_key = KeptKey([12_u8; 16]);
    let initial = Kept {
        scopes: vec![
            KeptEntry {
                key: first_key,
                scope: KeptScope {
                    whole: KeptRecord::from(vec![1_u8]),
                    files: BTreeMap::new(),
                },
            },
            KeptEntry {
                key: second_key,
                scope: KeptScope {
                    whole: KeptRecord::from(vec![2_u8]),
                    files: BTreeMap::new(),
                },
            },
        ],
    };
    adapter.keep(&initial).expect("initial keep succeeds");
    assert_eq!(adapter.read().expect("read succeeds"), initial);

    // Updating first_key replaces its payload and promotes it to most recent.
    let updated_first = KeptEntry {
        key: first_key,
        scope: KeptScope {
            whole: KeptRecord::from(vec![9_u8, 9_u8]),
            files: BTreeMap::new(),
        },
    };
    adapter
        .keep(&Kept {
            scopes: vec![updated_first.clone()],
        })
        .expect("replacement keep succeeds");
    let after_replace = adapter.read().expect("read after replace succeeds");
    assert_eq!(after_replace.scopes.len(), 2_usize);
    assert_eq!(after_replace.scopes[0].key, second_key);
    assert_eq!(after_replace.scopes[1], updated_first);

    // Keeping 9 distinct scopes evicts the oldest and keeps the 8 most recent.
    let nine: Vec<KeptEntry> = (20_u8..29_u8)
        .map(|seed| KeptEntry {
            key: KeptKey([seed; 16]),
            scope: KeptScope {
                whole: KeptRecord::from(vec![seed]),
                files: BTreeMap::new(),
            },
        })
        .collect();
    adapter
        .keep(&Kept { scopes: nine })
        .expect("eviction keep succeeds");
    let capped = adapter.read().expect("read after cap succeeds");
    assert_eq!(capped.scopes.len(), MAX_KEPT_SCOPES);
    assert_eq!(capped.scopes[0].key, KeptKey([21_u8; 16]));
    assert_eq!(
        capped.scopes[MAX_KEPT_SCOPES - 1_usize].key,
        KeptKey([28_u8; 16])
    );
}

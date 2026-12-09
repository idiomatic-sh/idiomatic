//! Behavioral proofs for [`super::service::PipelineService`] and bounded
//! [`super::types::SessionCache`].

use super::constants::SESSION_CACHE;
use super::service::{session_cache_get, session_cache_len, session_cache_put};
use super::types::{SessionCache, Unreadable};
use crate::domain::answer_codec::types::DigestKey;
use crate::outbound::corpus::types::ReadFailure;
use ryo_language::FilePath;
use ryo_programs::programs;
use ryo_symbols::{FrozenDictionary, TextId};

/// Builds a distinct 16-byte digest key from a counter.
fn key_for(ordinal: usize) -> DigestKey {
    let mut bytes = [0_u8; 16];
    let raw = u64::try_from(ordinal).unwrap_or(u64::MAX).to_le_bytes();
    if let Some(prefix) = bytes.get_mut(..8_usize) {
        prefix.copy_from_slice(&raw);
    }
    DigestKey(bytes)
}

/// Builds a minimal `Programs` handle for cache eviction tests.
fn empty_programs() -> ryo_programs::Programs {
    programs(
        FrozenDictionary::default(),
        TextId::from(0_u32),
        Vec::new(),
        Vec::new(),
    )
}

#[test]
fn session_cache_enforces_fifo_cap_at_session_cache_limit() {
    let cache = SessionCache::default();
    let total = SESSION_CACHE.saturating_add(5_usize);
    for ordinal in 0_usize..total {
        session_cache_put(&cache, key_for(ordinal), empty_programs());
    }

    assert_eq!(
        session_cache_len(&cache),
        SESSION_CACHE,
        "SessionCache must never grow beyond SESSION_CACHE entries"
    );
    assert!(
        session_cache_get(&cache, key_for(0_usize)).is_none(),
        "oldest entry must be evicted once SESSION_CACHE is exceeded"
    );
    assert!(
        session_cache_get(&cache, key_for(total.saturating_sub(1_usize))).is_some(),
        "most recent entry must remain resident"
    );
}

#[test]
fn session_cache_replaces_existing_key_without_growing() {
    let cache = SessionCache::default();
    let key = key_for(7_usize);
    session_cache_put(&cache, key, empty_programs());
    session_cache_put(&cache, key, empty_programs());
    assert_eq!(
        session_cache_len(&cache),
        1_usize,
        "reinserting an existing key must refresh in place without duplicating"
    );
    assert!(
        session_cache_get(&cache, key).is_some(),
        "refreshed key must remain readable"
    );
    let record = Unreadable {
        path: FilePath::from("missing.txt".to_owned()),
        reason: ReadFailure::from("denied".to_owned()),
    };
    assert_eq!(record.path.as_ref(), "missing.txt");
}

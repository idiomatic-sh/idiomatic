//! Behavioral contract proofs for `StreamSinkService` covering streaming, spilling, and errors.

use super::errors::StreamSinkError;
use super::factory;
use super::interface::StreamSinkServicePort;
use super::types::{StreamCacheSession, StreamCommitInput, StreamCommitKey, StreamFileIndex};
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::fixtures::fake::CacheFake;
use crate::outbound::cache::interface::CacheOutboundPort as _;
use crate::outbound::cache::types::{
    BatchToken, CacheByteCount, CacheDomainBounds, CacheEntryPath, CacheKey, CacheKindLimit,
    CacheModuleId, CacheOpenRequest, CacheProgramDigest, CacheRuleLimit, SourceSha256,
};
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::{Flag, KindBits, Offset, SyntaxAcceptance};
use ryo_operators::direct_match::interface::DirectHitSinkServicePort as _;
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

fn sample_hit() -> DirectHit {
    DirectHit {
        rule: RuleOrdinal(0_usize),
        id: NodeIdentity {
            start: Offset::from(0_u32),
            end: Offset::from(2_u32),
            kind: KindBits::from(0_u16),
        },
        start: Offset::from(0_u32),
        end: Offset::from(2_u32),
    }
}

fn sample_key(name: &str) -> CacheKey {
    CacheKey {
        path: CacheEntryPath(Arc::from(name)),
        source_len: CacheByteCount(16_u64),
        source_sha256: SourceSha256([5_u8; 32]),
        executable: Flag::Lowered,
        readable: Flag::Raised,
        module: CacheModuleId(Arc::from("")),
    }
}

fn check(service: &mut impl StreamSinkServicePort, batch_token: BatchToken) {
    let hit = sample_hit();
    service.begin_file(
        StreamFileIndex(0_usize),
        CacheByteCount(16_u64),
        StreamCacheSession::Disabled,
    );
    assert_eq!(service.on_hits(&[]), Ok(()));
    assert_eq!(service.on_hits(&[hit]), Ok(()));
    assert_eq!(
        service.finish_file(StreamCommitInput {
            key: StreamCommitKey::Disabled,
            acceptance: SyntaxAcceptance::Accepted,
            tail_hits: &[],
            diagnostics: &[],
        }),
        Ok(())
    );

    service.begin_file(
        StreamFileIndex(1_usize),
        CacheByteCount(16_u64),
        StreamCacheSession::Active(batch_token),
    );
    assert_eq!(service.on_hits(&[hit]), Ok(()));
    assert_eq!(service.on_hits(&[hit]), Ok(()));
    assert_eq!(
        service.finish_file(StreamCommitInput {
            key: StreamCommitKey::Enabled(sample_key("spilled.txt")),
            acceptance: SyntaxAcceptance::Accepted,
            tail_hits: &[hit],
            diagnostics: &[],
        }),
        Ok(())
    );

    service.begin_file(
        StreamFileIndex(2_usize),
        CacheByteCount(16_u64),
        StreamCacheSession::Active(batch_token),
    );
    assert_eq!(
        service.finish_file(StreamCommitInput {
            key: StreamCommitKey::Enabled(sample_key("direct.txt")),
            acceptance: SyntaxAcceptance::Accepted,
            tail_hits: &[hit],
            diagnostics: &[],
        }),
        Ok(())
    );

    service.begin_file(
        StreamFileIndex(3_usize),
        CacheByteCount(16_u64),
        StreamCacheSession::Active(BatchToken(999_999_u64)),
    );
    assert_eq!(service.on_hits(&[hit]), Err(WalkError::Library));
    assert_eq!(
        service.abort_file(),
        Err(StreamSinkError::Cache(CacheError::WriteIo))
    );
    assert_eq!(service.abort_file(), Ok(()));
}

#[test]
fn stream_sink_service_satisfies_contract_and_covers_error_variants() {
    let forwarded = Arc::new(AtomicUsize::new(0_usize));
    let forwarded_ref = Arc::clone(&forwarded);
    let cache = CacheFake::enabled();
    let opened = match cache.open_batch(CacheOpenRequest {
        fingerprint: CacheProgramDigest([3_u8; 32]),
        domain: CacheDomainBounds {
            rule_count: CacheRuleLimit(2_usize),
            kind_count: CacheKindLimit(2_usize),
        },
    }) {
        Ok(opened) => opened,
        Err(err) => panic!("open_batch failed: {err}"),
    };
    let mut service = factory::new(
        cache,
        move |_, chunk| {
            forwarded_ref.fetch_add(chunk.len(), Ordering::Relaxed);
            Ok(())
        },
        Off,
    );
    check(&mut service, opened.token);
    assert_eq!(forwarded.load(Ordering::Relaxed), 3_usize);

    let hit = sample_hit();
    let mut failing_sink = factory::new(
        CacheFake::disabled(),
        |_, _| Err(StreamSinkError::SinkFailed),
        Off,
    );
    failing_sink.begin_file(
        StreamFileIndex(4_usize),
        CacheByteCount(16_u64),
        StreamCacheSession::Disabled,
    );
    assert_eq!(failing_sink.on_hits(&[hit]), Err(WalkError::Library));
    assert_eq!(failing_sink.abort_file(), Err(StreamSinkError::SinkFailed));
}

#[test]
fn stream_sink_slices_oversized_chunks_and_refuses_mismatched_commit_keys() {
    let chunk_sizes = Arc::new(Mutex::new(Vec::new()));
    let chunk_sizes_ref = Arc::clone(&chunk_sizes);
    let cache = CacheFake::enabled();
    let opened = match cache.open_batch(CacheOpenRequest {
        fingerprint: CacheProgramDigest([4_u8; 32]),
        domain: CacheDomainBounds {
            rule_count: CacheRuleLimit(2_usize),
            kind_count: CacheKindLimit(2_usize),
        },
    }) {
        Ok(opened) => opened,
        Err(err) => panic!("open_batch failed: {err}"),
    };
    let mut service = factory::new(
        cache,
        move |_, chunk| {
            let mut guard = chunk_sizes_ref
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            guard.push(chunk.len());
            Ok(())
        },
        Off,
    );
    let oversized = vec![sample_hit(); 16_385_usize];
    service.begin_file(
        StreamFileIndex(0_usize),
        CacheByteCount(16_u64),
        StreamCacheSession::Disabled,
    );
    assert_eq!(service.on_hits(&oversized), Ok(()));
    assert_eq!(
        service.finish_file(StreamCommitInput {
            key: StreamCommitKey::Disabled,
            acceptance: SyntaxAcceptance::Accepted,
            tail_hits: &[],
            diagnostics: &[],
        }),
        Ok(())
    );
    let observed = chunk_sizes
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    assert_eq!(observed, vec![8_192_usize, 8_192_usize, 1_usize]);

    // (Open, Disabled) must fail closed with WriteIo and discard the open spill.
    service.begin_file(
        StreamFileIndex(1_usize),
        CacheByteCount(16_u64),
        StreamCacheSession::Active(opened.token),
    );
    assert_eq!(service.on_hits(&[sample_hit()]), Ok(()));
    assert_eq!(
        service.finish_file(StreamCommitInput {
            key: StreamCommitKey::Disabled,
            acceptance: SyntaxAcceptance::Accepted,
            tail_hits: &[],
            diagnostics: &[],
        }),
        Err(StreamSinkError::Cache(CacheError::WriteIo))
    );

    // (Idle, Disabled) must fail closed with WriteIo.
    service.begin_file(
        StreamFileIndex(2_usize),
        CacheByteCount(16_u64),
        StreamCacheSession::Active(opened.token),
    );
    assert_eq!(
        service.finish_file(StreamCommitInput {
            key: StreamCommitKey::Disabled,
            acceptance: SyntaxAcceptance::Accepted,
            tail_hits: &[],
            diagnostics: &[],
        }),
        Err(StreamSinkError::Cache(CacheError::WriteIo))
    );

    // (Disabled, Enabled) must fail closed with WriteIo.
    service.begin_file(
        StreamFileIndex(3_usize),
        CacheByteCount(16_u64),
        StreamCacheSession::Disabled,
    );
    assert_eq!(
        service.finish_file(StreamCommitInput {
            key: StreamCommitKey::Enabled(sample_key("mismatch.txt")),
            acceptance: SyntaxAcceptance::Accepted,
            tail_hits: &[],
            diagnostics: &[],
        }),
        Err(StreamSinkError::Cache(CacheError::WriteIo))
    );
}

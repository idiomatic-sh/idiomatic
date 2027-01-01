//! Shared behavioral contract that every `CacheOutboundPort` adapter and fake must pass.

use super::super::errors::CacheError;
use super::super::interface::CacheOutboundPort;
use super::super::types::{
    BatchToken, CacheByteCount, CacheDomainBounds, CacheEntryPath, CacheKey, CacheKindLimit,
    CacheModuleId, CacheOpenRequest, CacheOpenStatus, CacheProbe, CacheProgramDigest,
    CacheReplayStep, CacheRuleLimit, CachedOutcome, SourceSha256, StreamSpillCommit,
};
use ryo_language::{ByteSpan, Flag, KindBits, Offset, SyntaxAcceptance};
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};
use std::path::Path;
use std::sync::Arc;

/// Drain every replay chunk for `(batch, key)` and assert exact acceptance, hit, and diagnostic.
fn assert_replay(
    adapter: &impl CacheOutboundPort,
    batch: BatchToken,
    key: &CacheKey,
    expected_acceptance: SyntaxAcceptance,
    expected_hit: DirectHit,
    expected_diag: ByteSpan,
) {
    let replay = match adapter.open_replay(batch, key) {
        Ok(token) => token,
        Err(err) => panic!("open_replay must succeed: {err}"),
    };
    let mut hits = Vec::new();
    loop {
        match adapter.next_replay_step(batch, replay) {
            Ok(CacheReplayStep::Chunk(chunk)) => hits.extend(chunk),
            Ok(CacheReplayStep::Complete {
                acceptance,
                tail_hits,
                diagnostics,
            }) => {
                hits.extend(tail_hits);
                assert_eq!(acceptance, expected_acceptance);
                assert_eq!(hits, vec![expected_hit]);
                assert_eq!(diagnostics, vec![expected_diag]);
                return;
            }
            Err(err) => panic!("replay failed: {err}"),
        }
    }
}

/// Verify cold creation, direct recording, streamed hit spilling, atomic flush, and warm replay.
pub(crate) fn check(adapter: &impl CacheOutboundPort) {
    let request = CacheOpenRequest {
        fingerprint: CacheProgramDigest([7_u8; 32]),
        domain: CacheDomainBounds {
            rule_count: CacheRuleLimit(4_usize),
            kind_count: CacheKindLimit(8_usize),
        },
    };
    let key_a = CacheKey {
        path: CacheEntryPath(Arc::from("a.txt")),
        source_len: CacheByteCount(16_u64),
        source_sha256: SourceSha256([1_u8; 32]),
        executable: Flag::Lowered,
        readable: Flag::Raised,
        module: CacheModuleId(Arc::from("")),
    };
    let key_b = CacheKey {
        path: CacheEntryPath(Arc::from("b.txt")),
        source_len: CacheByteCount(24_u64),
        source_sha256: SourceSha256([2_u8; 32]),
        executable: Flag::Raised,
        readable: Flag::Raised,
        module: CacheModuleId(Arc::from("pkg.b")),
    };
    let hit = DirectHit {
        rule: RuleOrdinal(1_usize),
        id: NodeIdentity {
            start: Offset::from(0_u32),
            end: Offset::from(4_u32),
            kind: KindBits::from(2_u16),
        },
        start: Offset::from(0_u32),
        end: Offset::from(4_u32),
    };
    let diag = ByteSpan {
        start: Offset::from(2_u32),
        end: Offset::from(6_u32),
    };

    let cold = match adapter.open_batch(request) {
        Ok(opened) => opened,
        Err(err) => panic!("cold open must succeed: {err}"),
    };
    assert_eq!(cold.active, Flag::Raised);
    assert_eq!(cold.status, CacheOpenStatus::Created);
    assert_eq!(adapter.probe(cold.token, &key_a), Ok(CacheProbe::Miss));
    let outcome_a = CachedOutcome::Accepted {
        hits: Arc::from([hit]),
        diagnostics: Arc::from([diag]),
    };
    assert_eq!(
        adapter.record_outcome(cold.token, key_a.clone(), &outcome_a),
        Ok(())
    );
    let spill = match adapter.begin_hit_spill(cold.token, key_b.source_len) {
        Ok(token) => token,
        Err(err) => panic!("begin_hit_spill must succeed: {err}"),
    };
    assert_eq!(adapter.append_spill_hits(cold.token, spill, &[hit]), Ok(()));
    assert_eq!(
        adapter.commit_hit_spill(
            cold.token,
            spill,
            StreamSpillCommit {
                key: key_b.clone(),
                acceptance: SyntaxAcceptance::Rejected,
                diagnostics: vec![diag]
            },
        ),
        Ok(())
    );
    let aborted_spill = match adapter.begin_hit_spill(cold.token, key_b.source_len) {
        Ok(token) => token,
        Err(err) => panic!("begin_hit_spill for abort check must succeed: {err}"),
    };
    assert_eq!(
        adapter.append_spill_hits(cold.token, aborted_spill, &[hit]),
        Ok(())
    );
    adapter.discard_hit_spill(cold.token, aborted_spill);
    assert_eq!(
        adapter.append_spill_hits(cold.token, aborted_spill, &[hit]),
        Err(CacheError::WriteIo)
    );
    assert_eq!(adapter.flush_batch(cold.token), Ok(()));

    let warm = match adapter.open_batch(request) {
        Ok(opened) => opened,
        Err(err) => panic!("warm open must succeed: {err}"),
    };
    assert_eq!(warm.status, CacheOpenStatus::Loaded);
    assert!(matches!(
        adapter.probe(warm.token, &key_a),
        Ok(CacheProbe::Hit { .. })
    ));
    assert!(matches!(
        adapter.probe(warm.token, &key_b),
        Ok(CacheProbe::Hit { .. })
    ));
    assert_replay(
        adapter,
        warm.token,
        &key_a,
        SyntaxAcceptance::Accepted,
        hit,
        diag,
    );
    assert_replay(
        adapter,
        warm.token,
        &key_b,
        SyntaxAcceptance::Rejected,
        hit,
        diag,
    );
    adapter.discard_batch(warm.token);
    assert_eq!(
        adapter.probe(warm.token, &key_a),
        Err(CacheError::ReadIo),
        "probe after discard_batch must fail closed"
    );
    assert_eq!(
        adapter.probe(BatchToken(u64::MAX), &key_a),
        Err(CacheError::ReadIo),
        "probe with unknown batch token must fail closed"
    );
    let missing = CacheEntryPath(Arc::from("nonexistent-ryo-contract-probe.txt"));
    assert_eq!(
        adapter.stat_disk_bytes(Path::new("/nonexistent-ryo-contract-dir"), &missing),
        CacheByteCount(0_u64),
        "stat_disk_bytes on a missing path must report zero bytes"
    );
    assert_eq!(
        adapter.read_disk_source(Path::new("/nonexistent-ryo-contract-dir"), &missing),
        Err(CacheError::ReadIo),
        "read_disk_source on a missing path must fail with ReadIo"
    );
}

//! `query`'s `cache` provider variant benchmark comparing `discard`, `file`, and `memory`.
use crate::outbound::corpus::memory::InnerOff;
use divan::Bencher;
use ryo_query::outbound::cache::factory as cache_factory;
use ryo_query::outbound::cache::interface::CacheOutboundPort as _;
use ryo_query::outbound::cache::types::{
    BuildIdentity, CacheBuild, CacheDirectory, CacheLocation, Kept, KeptEntry, KeptKey, KeptRecord,
    KeptScope,
};
use std::sync::atomic::{AtomicU64, Ordering};

/// Number of scopes written per batch.
const ENTRIES: usize = 16;

/// Every cache adapter built by `cache::factory`.
#[derive(Clone, Copy, Debug)]
enum Variant {
    /// No-op discard adapter.
    Discard,
    /// On-disk findings store.
    File,
    /// Bounded in-memory findings store.
    Memory,
}

impl Variant {
    /// Every adapter variant measured back to back.
    const ALL: [Self; 3] = [Self::Discard, Self::File, Self::Memory];
}

/// Builds a fresh `Kept` payload with `ENTRIES` distinct scopes for one iteration
/// so `file` and `memory` perform real writes rather than `Unchanged` no-ops.
fn sample_kept(iteration: u64) -> Kept {
    let mut scopes = Vec::with_capacity(ENTRIES);
    for ix in 0..ENTRIES {
        let mut key = [0_u8; 16];
        key[0..8].copy_from_slice(&iteration.to_le_bytes());
        key[8..16].copy_from_slice(&u64::try_from(ix).unwrap_or(u64::MAX).to_le_bytes());
        scopes.push(KeptEntry {
            key: KeptKey::from(key),
            scope: KeptScope {
                whole: KeptRecord::from(format!("whole-scope-{iteration}-{ix:04}").into_bytes()),
            },
        });
    }
    Kept { scopes }
}

/// Runs a fresh `keep` (real write, not an `Unchanged` no-op) followed by `read`
/// on each `cache` adapter variant.
#[divan::bench(args = Variant::ALL)]
fn keep_and_read(bencher: Bencher<'_, '_>, variant: Variant) {
    let counter = AtomicU64::new(1);
    match variant {
        Variant::Discard => {
            let adapter = cache_factory::discard(InnerOff);
            bencher
                .with_inputs(|| sample_kept(counter.fetch_add(1, Ordering::Relaxed)))
                .bench_local_values(|kept| {
                    adapter.keep(&kept).expect("discard keep succeeds");
                    adapter.read().map_or(0, |out| out.scopes.len())
                });
        }
        Variant::File => {
            bencher
                .with_inputs(|| {
                    let dir = tempfile::tempdir().expect("temp cache dir created");
                    let kept = sample_kept(counter.fetch_add(1, Ordering::Relaxed));
                    (dir, kept)
                })
                .bench_local_values(|(dir, kept)| {
                    let adapter = cache_factory::file(
                        CacheLocation {
                            directory: CacheDirectory::from(dir.path().to_path_buf()),
                            build: CacheBuild::Explicit(BuildIdentity::from("bench-cache-file")),
                        },
                        InnerOff,
                    );
                    adapter.keep(&kept).expect("file keep succeeds");
                    adapter.read().map_or(0, |out| out.scopes.len())
                });
        }
        Variant::Memory => {
            bencher
                .with_inputs(|| {
                    let adapter = cache_factory::memory(InnerOff);
                    let kept = sample_kept(counter.fetch_add(1, Ordering::Relaxed));
                    (adapter, kept)
                })
                .bench_local_values(|(adapter, kept)| {
                    adapter.keep(&kept).expect("memory keep succeeds");
                    adapter.read().map_or(0, |out| out.scopes.len())
                });
        }
    }
}

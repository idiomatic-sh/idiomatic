//! `query`'s `cache` provider variant benchmark comparing `discard`, `file`, and `memory`.

use crate::outbound::corpus::memory::InnerOff;
use ryo_query::outbound::cache::factory::{discard, file, memory};
use ryo_query::outbound::cache::interface::CachePort as _;
use ryo_query::outbound::cache::types::{
    BuildIdentity, CacheBuild, CacheDirectory, CacheLocation, Kept, KeptEntry, KeptKey, KeptRecord,
    KeptScope,
};
use std::collections::BTreeMap;

/// Number of file records kept in one scope snapshot.
const ENTRIES: usize = 32;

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

/// Builds a synthetic `Kept` payload with `ENTRIES` file records.
fn sample_kept() -> Kept {
    let mut files = BTreeMap::new();
    for ix in 0..ENTRIES {
        let mut key = [0_u8; 16];
        key[0] = u8::try_from(ix).unwrap_or(u8::MAX);
        let _prev = files.insert(
            KeptKey::from(key),
            KeptRecord::from(format!("record-{ix:04}").into_bytes()),
        );
    }
    Kept {
        scopes: vec![KeptEntry {
            key: KeptKey::from([7_u8; 16]),
            scope: KeptScope {
                whole: KeptRecord::from(b"whole-scope".to_vec()),
                files,
            },
        }],
    }
}

/// Runs `keep` followed by `read` on each `cache` adapter variant.
#[divan::bench(args = Variant::ALL)]
fn keep_and_read(bencher: divan::Bencher<'_, '_>, variant: Variant) {
    let kept = sample_kept();
    let dir = tempfile::tempdir().expect("temp cache dir created");
    match variant {
        Variant::Discard => {
            let adapter = discard(InnerOff);
            bencher.bench_local(|| {
                adapter.keep(&kept).expect("discard keep succeeds");
                adapter.read().map_or(0, |out| out.scopes.len())
            });
        }
        Variant::File => {
            let adapter = file(
                CacheLocation {
                    directory: CacheDirectory::from(dir.path().to_path_buf()),
                    build: CacheBuild::Explicit(BuildIdentity::from("bench-cache-file")),
                },
                InnerOff,
            );
            bencher.bench_local(|| {
                adapter.keep(&kept).expect("file keep succeeds");
                adapter.read().map_or(0, |out| out.scopes.len())
            });
        }
        Variant::Memory => {
            let adapter = memory(InnerOff);
            bencher.bench_local(|| {
                adapter.keep(&kept).expect("memory keep succeeds");
                adapter.read().map_or(0, |out| out.scopes.len())
            });
        }
    }
}

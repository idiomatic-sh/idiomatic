// Compile probes of outbound/cache: its listed interface used the way the moved code and its one caller use it.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use ryo_cache::outbound::cache::factory;
use ryo_cache::outbound::cache::interface::CachePort;
use ryo_cache::{
    BuildIdentity, CacheDirectory, CacheError, CacheFailure, CacheLocation, KeyField, KeyWriter, Kept, KeptKey,
    KeptRecord, KeptScope, RecordBytes, RecordNumber, RecordReader, RecordTruncated, RecordWriter, ScopeLookup,
};
use ryo_measure::InstrumentsOff;

/// Ledger L57 and L79 (proof): the cache makes the running build's identity or answers why it cannot, as build 139's
/// `?` does (mirrors `let executable = std::env::current_exe()?;`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:447); the edge composes `file` only on `Ok`.
pub fn running_build_feeds_file(directory: CacheDirectory) -> Result<impl CachePort, CacheError> {
    let build: BuildIdentity = factory::running_build()?;
    Ok(factory::file(CacheLocation { directory, build }, InstrumentsOff::new()))
}

/// Ledger L79 (Proof line): the identity read answers a `Result`.
pub fn b() -> Result<BuildIdentity, CacheError> {
    factory::running_build()
}

/// Ledger L79: the new variant, matched by name as a caller prints it.
pub fn unidentified(error: &CacheError) -> bool {
    match error {
        CacheError::Unidentified { reason } => !reason.0.is_empty(),
        CacheError::Unreadable { .. } | CacheError::Unwritable { .. } => false,
    }
}

/// What the probe's kept-run adapter answers: lint's `KeptLookup` in shape, owned (ledger L45, review N2).
pub enum OwnedLookup {
    /// A clone of the scope the last run kept.
    Found(KeptScope),
    /// Nothing kept under the key.
    Missing,
}

/// Ledger L45 (consumer) and review N2: lint's `cached(C)` adapter reads its store once per call into a snapshot behind
/// a lock and hands back a clone of the scope, so nothing borrows past the call; it puts each round's scopes and keeps
/// once (mirrors `.map(|(_, held)| held.clone())` @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:380).
pub struct KeptRunCached<C: CachePort> {
    /// The store handed in: `memory` or `file` in the product.
    store: C,
    /// The snapshot read at the call's first look-up; dropped at `keep` so the next call reads again.
    snapshot: Mutex<HashMap<u8, Kept>>,
}

/// The one slot the snapshot map uses: the probe keeps one snapshot per adapter.
const CALL: u8 = 0;

impl<C: CachePort> KeptRunCached<C> {
    /// Takes the store.
    pub fn new(store: C) -> Self {
        Self { store, snapshot: Mutex::new(HashMap::new()) }
    }
    /// One look-up: reads the store once per call (a failed read answers as an empty store), then clones the scope.
    pub fn lookup(&self, key: &KeptKey) -> OwnedLookup {
        let mut held = self.snapshot.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = held.entry(CALL).or_insert_with(|| self.store.read().unwrap_or_default());
        match kept.find(key) {
            ScopeLookup::Found(scope) => OwnedLookup::Found(scope.clone()),
            ScopeLookup::Missing => OwnedLookup::Missing,
        }
    }
    /// One keep per call: every round scope is put, the store kept once, the snapshot dropped.
    pub fn keep(&self, round: Vec<(KeptKey, KeptScope)>) -> Result<(), CacheError> {
        let mut held = self.snapshot.lock().unwrap_or_else(PoisonError::into_inner);
        let mut kept = held.remove(&CALL).unwrap_or_default();
        for (key, scope) in round {
            kept.put(key, scope);
        }
        self.store.keep(&kept)
    }
}

/// The trait another crate implements: a counting fake of `CachePort` with realistic fields, as lint's
/// `a_lint_call_reads_once_and_keeps_once` needs (mirrors main's fake,
/// `pub struct LintStoreFake {` @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/fixtures/fake.rs:21).
pub struct CountingStore {
    /// What a read answers.
    kept: Arc<Mutex<Kept>>,
    /// Reads and keeps so far, by call name.
    calls: Arc<Mutex<HashMap<&'static str, usize>>>,
}

impl CachePort for CountingStore {
    fn read(&self) -> Result<Kept, CacheError> {
        *self.calls.lock().unwrap_or_else(PoisonError::into_inner).entry("read").or_default() += 1;
        Ok(self.kept.lock().unwrap_or_else(PoisonError::into_inner).clone())
    }
    fn keep(&self, kept: &Kept) -> Result<(), CacheError> {
        *self.calls.lock().unwrap_or_else(PoisonError::into_inner).entry("keep").or_default() += 1;
        kept.clone_into(&mut self.kept.lock().unwrap_or_else(PoisonError::into_inner));
        Ok(())
    }
}

/// Ledger L45 (consumer): `cached<C: CachePort + 'static>(C)` takes a boxed store and every factory's store, and the
/// adapter is shared across workers (`Send + Sync`), as lint holds it (mirrors
/// `pub fn cached<C: ryo_cache::outbound::cache::interface::CachePort + 'static>(C)` in inbound/lint/api.txt).
pub fn every_store_fits_cached() -> Vec<Arc<dyn Send + Sync>> {
    let boxed: Box<dyn CachePort> = Box::new(factory::memory(InstrumentsOff::new()));
    vec![
        Arc::new(KeptRunCached::new(boxed)),
        Arc::new(KeptRunCached::new(factory::memory(InstrumentsOff::new()))),
        Arc::new(KeptRunCached::new(factory::discard(InstrumentsOff::new()))),
    ]
}

/// Review B3: one frame. A number is K's 8-byte little-endian u64 both ways, and a byte string is length-prefixed
/// (mirrors `self.0.extend_from_slice(&value.to_le_bytes());` @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:483).
pub fn a_record_reads_back(text: &[u8]) -> Result<(RecordNumber, usize), RecordTruncated> {
    let mut writer = RecordWriter::default();
    writer.number(RecordNumber(7));
    writer.bytes(RecordBytes(text));
    let record: KeptRecord = writer.record();
    let mut reader = RecordReader::new(&record);
    let number = reader.number()?;
    let RecordBytes(read) = reader.bytes()?;
    Ok((number, read.len()))
}

/// Review N7: the derives the moved code and its tests use: a key in a hashed map, a scope compared and printed, a key
/// made by the default writer (mirrors `scope.files.insert(file.try_into().ok()?, read_answer(&mut input)?);`
/// @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:677).
pub fn keys_and_scopes_compare(fields: &[&[u8]], scope: &KeptScope) -> (HashMap<KeptKey, KeptScope>, String) {
    let mut writer = KeyWriter::default();
    for field in fields {
        writer.field(KeyField(field));
    }
    let key = writer.key();
    let mut map = HashMap::new();
    map.insert(key, scope.clone());
    let same = map.get(&key) == Some(scope);
    (map, format!("{same} {scope:?} {:?}", Kept::default()))
}

/// Review N7: `CacheError` is an error a caller prints and boxes (mirrors main's
/// `#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]` @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/errors.rs:4).
pub fn a_cache_error_prints(directory: CacheDirectory) -> Box<dyn std::error::Error + Send + Sync> {
    let error = CacheError::Unwritable { directory, reason: CacheFailure("disk full".into()) };
    Box::new(error)
}

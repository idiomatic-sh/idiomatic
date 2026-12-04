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
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:447); the edge retains the identity result.
pub fn running_build_feeds_file(path: std::path::PathBuf) -> impl CachePort {
    let directory = CacheDirectory(path);
    let build = factory::running_build();
    factory::file(CacheLocation { directory, build }, InstrumentsOff::new())
}

/// Ledger L79 (Proof line): the identity read answers a Result (stored.rs:447-454).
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

/// A generic store holder, mirroring lint's cached(C). K kept.rs:376-381 clones a matching scope.
pub struct KeptRunCached<C: CachePort> {
    /// The injected store can serve several independent calls.
    store: C,
}

/// The snapshot belongs to the caller until its round completes (SDK session/entry.rs:44-60).
pub struct Call(Kept);

impl Call {
    /// Clone only the selected scope; the answer remains usable after consuming the call.
    pub fn scope(&self, key: &KeptKey) -> OwnedLookup {
        match self.0.find(key) {
            ScopeLookup::Found(scope) => OwnedLookup::Found(scope.clone()),
            ScopeLookup::Missing => OwnedLookup::Missing,
        }
    }
}

impl<C: CachePort> KeptRunCached<C> {
    /// Injects the store at composition.
    pub fn new(store: C) -> Self {
        Self { store }
    }
    /// Read errors reach the caller before any scope can be inspected.
    pub fn lookup(&self) -> Result<Call, CacheError> {
        self.store.read().map(Call)
    }
    /// Consume this call and pass only its changed scopes to the store.
    pub fn keep(&self, _call: Call, round: Vec<(KeptKey, KeptScope)>) -> Result<(), CacheError> {
        let mut updates = Kept::default();
        for (key, scope) in round {
            updates.put(key, scope);
        }
        self.store.keep(&updates)?;
        Ok(())
    }
}

/// Findings 11/23, M3.46: two overlapping call handles retain independently owned snapshots (entry.rs:44-60).
pub fn overlap<C: CachePort>(port: &KeptRunCached<C>, key: KeptKey, changed: KeptScope)
    -> Result<(OwnedLookup, OwnedLookup), CacheError>
{
    let first = port.lookup()?;
    let second = port.lookup()?;
    let found = first.scope(&key);
    port.keep(first, vec![(key, changed)])?;
    let other = second.scope(&key);
    port.keep(second, Vec::new())?;
    Ok((found, other))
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
pub fn every_store_fits_cached(path: std::path::PathBuf) -> Vec<Arc<dyn Send + Sync>> {
    let boxed: Box<dyn CachePort> = Box::new(factory::memory(InstrumentsOff::new()));
    vec![
        Arc::new(KeptRunCached::new(boxed)),
        Arc::new(KeptRunCached::new(running_build_feeds_file(path))),
        Arc::new(KeptRunCached::new(factory::memory(InstrumentsOff::new()))),
        Arc::new(KeptRunCached::new(factory::discard(InstrumentsOff::new()))),
    ]
}

/// Findings 7/19/24: type-check borrowed byte access and reciprocal scalar conversions (K kept.rs:479-542).
/// Exact widths, byte order, payload equality and truncation are runtime assertions in tests.tsv.
pub fn a_record_reads_back(text: &[u8]) -> Result<(u8, u64, bool), RecordTruncated> {
    let mut writer = RecordWriter::default();
    writer.tag(ryo_cache::RecordTag::from(1_u8));
    writer.number(RecordNumber::from(7_u64));
    writer.bytes(RecordBytes::from(text));
    let record: KeptRecord = writer.record();
    let mut reader = RecordReader::new(&record);
    let tag = u8::from(reader.tag()?);
    let number = u64::from(reader.number()?);
    Ok((tag, number, reader.bytes()?.as_ref() == text))
}

/// Review N7: the derives the moved code and its tests use: a key in a hashed map, a scope compared and printed, a key
/// made by the default writer (mirrors `scope.files.insert(file.try_into().ok()?, read_answer(&mut input)?);`
/// @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:677).
pub fn keys_and_scopes_compare(fields: &[&[u8]], scope: &KeptScope) -> (HashMap<KeptKey, KeptScope>, String) {
    let mut writer = KeyWriter::default();
    for field in fields {
        writer.field(KeyField::from(*field));
    }
    let key = writer.key();
    let mut map = HashMap::new();
    map.insert(key, scope.clone());
    let same = map.get(&key) == Some(scope);
    (map, format!("{same} {scope:?} {:?}", Kept::default()))
}

/// Review N7: `CacheError` is an error a caller prints and boxes (mirrors main's
/// `#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]` @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/errors.rs:4).
pub fn a_cache_error_prints(directory: CacheDirectory) -> (String, Box<dyn std::error::Error + Send + Sync>) {
    let error = CacheError::Unwritable { directory, reason: CacheFailure("disk full".into()) };
    (error.to_string(), Box::new(error))
}

/// M1.3/5, finding 6: the public stores accept a recorder and all six point names reach its verifier (K:640-728).
pub fn point_coverage(location: CacheLocation) -> Result<(), CacheError> {
    use ryo_cache::CachePoint::{Keep, KeepEncode, KeepIo, Read, ReadDecode, ReadIo};
    use ryo_measure::PointName;
    use ryo_measure::instruments::fixtures::recording_instruments::service::RecordingInstruments;
    const READ: PointName = PointName::literal(b"cache.read");
    let kit = RecordingInstruments::new();
    let _empty = factory::discard(kit.clone()).read()?;
    let _memory = factory::memory(kit.clone()).read()?;
    let store = factory::file(location, kit.clone());
    let mut updates = Kept::default();
    updates.put(KeyWriter::new().key(), KeptScope {
        whole: RecordWriter::new().record(),
        files: Default::default(),
    });
    store.keep(&updates)?;
    let _snapshot = store.read()?;
    let points = [Read, ReadIo, ReadDecode, Keep, KeepEncode, KeepIo].map(PointName::from);
    assert_eq!(<&'static str>::from(points[0]), <&'static str>::from(READ));
    ryo_measure::reports_every_point(&kit.events(), &points);
    Ok(())
}

/// Findings 2/8/9: even a failed identity composes a native-path file store. Only read is fallible (entry.rs:51-52).
pub fn retained_failure(path: std::path::PathBuf, reason: CacheFailure) -> Result<Kept, CacheError> {
    let location = CacheLocation {
        directory: CacheDirectory(path),
        build: Err(CacheError::Unidentified { reason }),
    };
    factory::file(location, InstrumentsOff::new()).read()
}

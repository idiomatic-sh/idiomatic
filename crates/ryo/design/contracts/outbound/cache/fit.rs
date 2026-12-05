// Compile probes of outbound/cache: its listed interface used the way the moved code and its one caller use it.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use ryo_cache::outbound::cache::factory;
use ryo_cache::outbound::cache::interface::CachePort;
use ryo_cache::{
    BuildIdentity, CacheDirectory, CacheError, CacheFailure, CacheLocation, KeyField, KeyWriter, Kept, KeptKey,
    KeptRecord, KeptScope, RecordBytes, RecordNumber, RecordReader, RecordTruncated, RecordWriter, ScopeLookup,
};
use ryo_measure::instruments::interface::Instruments;
use ryo_measure::instruments::types::{OutcomeName, PointName, RowsIn, RowsOut};

/// Ledger L57 and L79 (proof): the cache makes the running build's identity or answers why it cannot, as build 139's
/// `?` does (mirrors `let executable = std::env::current_exe()?;`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:447); the edge retains the identity result.
pub fn running_build_feeds_file(path: std::path::PathBuf) -> impl CachePort {
    let directory = CacheDirectory(path);
    let build = factory::running_build();
    factory::file(CacheLocation { directory, build }, LocalKit::default())
}

/// Ledger L79 (Proof line): the identity read answers a Result (stored.rs:447-454).
pub fn b() -> Result<BuildIdentity, CacheError> {
    factory::running_build()
}

/// Ledger L79: read the retained refusal's reason (2a207464c SDK lint/session/entry.rs:51–52,297).
pub fn unidentified(error: &CacheError) -> bool {
    match error {
        CacheError::Unidentified { .. } => !error.to_string().is_empty(),
        CacheError::Unreadable { .. } | CacheError::Unwritable { .. } => false,
    }
}

/// A local retaining implementation exercises the public CachePort contract and ordered updates.
struct CountingStore {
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
        self.kept.lock().unwrap_or_else(PoisonError::into_inner).merge(kept);
        Ok(())
    }
}

/// Each cache factory supplies the same boxed port (SDK session/entry.rs:297).
pub fn stores(path: std::path::PathBuf) -> Vec<Box<dyn CachePort>> {
    vec![Box::new(running_build_feeds_file(path)), Box::new(factory::memory(LocalKit::default())),
         Box::new(factory::discard(LocalKit::default()))]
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
    let error = CacheError::Unwritable { directory, reason: CacheFailure::from(String::from("disk full")) };
    assert_eq!(error.to_string(), "disk full");
    (error.to_string(), Box::new(error))
}

/// In-process observations belonging only to this probe.
#[derive(Clone, Default)]
struct LocalKit {
    /// Entered and completed spans, in call order.
    events: Arc<Mutex<Vec<(PointName, bool)>>>,
}

impl Instruments for LocalKit {
    type Start = PointName;

    fn enter(&self, point: PointName) -> Self::Start {
        self.events.lock().unwrap().push((point, true));
        point
    }

    fn leave(&self, point: Self::Start, _: RowsIn, _: RowsOut) {
        self.events.lock().unwrap().push((point, false));
    }

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

/// File publication and reload enter and leave the six named regions (K:640–728).
pub fn point_coverage(location: CacheLocation) -> Result<(), CacheError> {
    let kit = LocalKit::default();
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
    let events = kit.events.lock().unwrap();
    let mut stack = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for &(point, entered) in events.iter() {
        if entered {
            stack.push(point);
            seen.insert(<&'static str>::from(point));
        } else {
            assert_eq!(stack.pop(), Some(point));
        }
    }
    assert!(stack.is_empty());
    assert_eq!(seen, ["cache.read", "cache.read.io", "cache.read.decode", "cache.keep",
                      "cache.keep.encode", "cache.keep.io"].into());
    Ok(())
}

/// Findings 2/8/9: even a failed identity composes a native-path file store. Construction is infallible and read returns the retained error (entry.rs:51-52).
pub fn retained_failure(path: std::path::PathBuf, reason: CacheFailure) -> Result<Kept, CacheError> {
    let location = CacheLocation {
        directory: CacheDirectory(path),
        build: Err(CacheError::Unidentified { reason }),
    };
    factory::file(location, LocalKit::default()).read()
}

/// External persistence and a retaining fake use the same replacement order (K kept.rs:179–186,689–710).
pub fn ordered_updates() -> Result<(), CacheError> {
    let store = CountingStore { kept: Arc::default(), calls: Arc::default() };
    let key = |n: u8| {
        let mut writer = KeyWriter::new();
        writer.field(KeyField::from([n].as_slice()));
        writer.key()
    };
    let scope = |n: u8| KeptScope {
        whole: {
            let mut writer = RecordWriter::new();
            writer.tag(n.into());
            writer.record()
        },
        files: Default::default(),
    };
    let mut first = Kept::default();
    first.put(key(0), scope(0));
    store.keep(&first)?;
    let mut second = Kept::default();
    second.put(key(1), scope(1));
    store.keep(&second)?;
    let both = store.read()?;
    assert_eq!(both.recent().map(|entry| *entry.key).collect::<Vec<_>>(), [key(0), key(1)]);
    for n in 2..=9 {
        second.put(key(n), scope(n));
    }
    second.put(key(1), scope(99));
    assert_eq!(second.recent().count(), 9);
    store.keep(&second)?;
    let latest = store.read()?;
    let ordered: Vec<_> = latest.recent().map(|entry| *entry.key).collect();
    assert_eq!(ordered, [3, 4, 5, 6, 7, 8, 9, 1].map(key));
    let last = latest.recent().last().unwrap();
    assert_eq!(RecordReader::new(&last.scope.whole).tag().map(u8::from), Ok(99));
    assert!(matches!(latest.find(&key(2)), ScopeLookup::Missing));
    Ok(())
}

/// Local adapter tests exercise retaining and discard behavior through the boxed cache port.
pub fn local_store_behavior(key: KeptKey, scope: KeptScope) -> Result<(), CacheError> {
    let memory: Box<dyn CachePort> = Box::new(factory::memory(LocalKit::default()));
    let discard: Box<dyn CachePort> = Box::new(factory::discard(LocalKit::default()));
    let mut changes = Kept::default();
    changes.put(key, scope.clone());
    assert_eq!(memory.read()?, Kept::default());
    assert_eq!(discard.read()?, Kept::default());
    memory.keep(&changes)?;
    discard.keep(&changes)?;
    assert_eq!(memory.read()?.find(&key), ScopeLookup::Found(&scope));
    assert_eq!(discard.read()?, Kept::default());
    Ok(())
}

//! Packed content-addressed per-file warm cache for `e2e-shootout` warm-pass benchmarks.

use ryo_relations::description::types::ProviderCapabilities;
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::hash::{Hash as _, Hasher};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

const MAGIC: &[u8; 8] = b"RYOE0003";
const TAG_REJECTED: u8 = 0;
const TAG_HITS: u8 = 1;
const CHECKSUM_BYTES: usize = 32;
const HIT_BYTES: usize = 12;
const MAX_FILE_BYTES: usize = 1024 * 1024 * 1024;
pub(crate) const MAX_ENTRIES: usize = 262_144;
const MAX_HITS_PER_FILE: usize = 4_194_304;
const MAX_PATH_BYTES: usize = 65_536;
const STREAM_BUFFER_BYTES: usize = 64 * 1024;
const HIT_CHUNK_COUNT: usize = 512;

static TMP_FILE_SEQ: AtomicU64 = AtomicU64::new(0);
static BINARY_DIGEST: OnceLock<Result<[u8; 32], WarmCacheError>> = OnceLock::new();

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CacheKey {
    pub(crate) path: Box<str>,
    pub(crate) len: u64,
    pub(crate) sha256: [u8; 32],
    pub(crate) executable: bool,
    pub(crate) readable: bool,
    pub(crate) module: Box<str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CachedFile {
    Rejected,
    Hits(Arc<[(u32, u32, u32)]>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WarmCacheError {
    ReadIo,
    WriteIo,
    LimitExceeded,
    Corrupt,
    DuplicateKey,
    EncodingOverflow,
}

impl fmt::Display for WarmCacheError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadIo => formatter.write_str("failed to read warm cache file"),
            Self::WriteIo => formatter.write_str("failed to persist warm cache file"),
            Self::LimitExceeded => formatter.write_str("warm cache payload exceeded bounds"),
            Self::Corrupt => formatter.write_str("warm cache payload is corrupt or incompatible"),
            Self::DuplicateKey => formatter.write_str("warm cache payload contained duplicate key"),
            Self::EncodingOverflow => formatter.write_str("warm cache serialization overflowed"),
        }
    }
}

pub(crate) struct WarmCache {
    entries: BTreeMap<CacheKey, CachedFile>,
    pending: BTreeMap<CacheKey, CachedFile>,
    file_path: Option<PathBuf>,
    fingerprint: [u8; 32],
    active_rule_count: usize,
    dirty: bool,
    loaded_from_disk: bool,
}

struct WarmCacheLockGuard {
    lock_file: File,
}

impl WarmCacheLockGuard {
    fn acquire(dir: &Path, cache_file: &Path) -> Result<Self, WarmCacheError> {
        if fs::create_dir_all(dir).is_err() {
            return Err(WarmCacheError::WriteIo);
        }
        let file_name = cache_file
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("cache");
        let lock_path = dir.join(format!(".{file_name}.lock"));
        let Ok(lock_file) = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&lock_path)
        else {
            return Err(WarmCacheError::WriteIo);
        };
        if lock_file.lock().is_err() {
            return Err(WarmCacheError::WriteIo);
        }
        Ok(Self { lock_file })
    }
}

impl Drop for WarmCacheLockGuard {
    fn drop(&mut self) {
        let _ = self.lock_file.unlock();
    }
}

struct Sha256Hasher {
    inner: Sha256,
}

impl Sha256Hasher {
    fn new() -> Self {
        Self {
            inner: Sha256::new(),
        }
    }

    fn write_len_bytes(&mut self, bytes: &[u8]) {
        let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        self.inner.update(len.to_le_bytes());
        self.inner.update(bytes);
    }

    fn finish_digest(self) -> [u8; 32] {
        self.inner.finalize().into()
    }
}

impl Hasher for Sha256Hasher {
    fn finish(&self) -> u64 {
        0
    }

    fn write(&mut self, bytes: &[u8]) {
        self.write_len_bytes(bytes);
    }
}

pub(crate) fn current_binary_digest() -> Result<[u8; 32], WarmCacheError> {
    *BINARY_DIGEST.get_or_init(|| {
        let exe = std::env::current_exe().map_err(|_| WarmCacheError::ReadIo)?;
        let mut handle = fs::File::open(exe).map_err(|_| WarmCacheError::ReadIo)?;
        let mut hasher = Sha256::new();
        let mut buf = [0_u8; 65_536];
        loop {
            let read = handle.read(&mut buf).map_err(|_| WarmCacheError::ReadIo)?;
            if read == 0 {
                break;
            }
            hasher.update(&buf[..read]);
        }
        Ok(hasher.finalize().into())
    })
}

pub(crate) fn pack_fingerprint<'a>(
    prefix: &str,
    provider_identity: &str,
    capabilities: ProviderCapabilities,
    binary_digest: [u8; 32],
    modules: impl Iterator<Item = (&'a str, &'a str)>,
    rules: impl Iterator<Item = (&'a str, &'a str)>,
) -> [u8; 32] {
    let mut hasher = Sha256Hasher::new();
    hasher.inner.update(b"e2e-warm-cache-v3\0");
    hasher.write_len_bytes(prefix.as_bytes());
    hasher.write_len_bytes(provider_identity.as_bytes());
    capabilities.hash(&mut hasher);
    hasher.inner.update(binary_digest);
    hasher.inner.update(b"\0modules\0");
    for (name, body) in modules {
        hasher.write_len_bytes(name.as_bytes());
        hasher.write_len_bytes(body.as_bytes());
    }
    hasher.inner.update(b"\0rules\0");
    for (name, body) in rules {
        hasher.write_len_bytes(name.as_bytes());
        hasher.write_len_bytes(body.as_bytes());
    }
    hasher.finish_digest()
}

pub(crate) fn file_key(
    path: &str,
    bytes: &[u8],
    executable: bool,
    readable: bool,
    module: &str,
) -> CacheKey {
    CacheKey {
        path: Box::from(path),
        len: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
        sha256: Sha256::digest(bytes).into(),
        executable,
        readable,
        module: Box::from(module),
    }
}

fn hex_digest(bytes: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &byte in bytes {
        out.push(char::from(HEX[usize::from(byte >> 4)]));
        out.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    out
}

struct HashingReader<R> {
    inner: R,
    hasher: Sha256,
    total_read: usize,
    max_file_bytes: usize,
}

impl<R: Read> HashingReader<R> {
    fn new(inner: R, max_file_bytes: usize) -> Self {
        Self {
            inner,
            hasher: Sha256::new(),
            total_read: 0,
            max_file_bytes,
        }
    }

    fn read_body_exact(&mut self, buf: &mut [u8]) -> Result<(), WarmCacheError> {
        let Some(next) = self.total_read.checked_add(buf.len()) else {
            return Err(WarmCacheError::LimitExceeded);
        };
        if next > self.max_file_bytes {
            return Err(WarmCacheError::LimitExceeded);
        }
        match self.inner.read_exact(buf) {
            Ok(()) => {
                self.total_read = next;
                self.hasher.update(buf);
                Ok(())
            }
            Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => Err(WarmCacheError::Corrupt),
            Err(_) => Err(WarmCacheError::ReadIo),
        }
    }

    fn read_array<const N: usize>(&mut self) -> Result<[u8; N], WarmCacheError> {
        let mut arr = [0_u8; N];
        self.read_body_exact(&mut arr)?;
        Ok(arr)
    }

    fn read_u8(&mut self) -> Result<u8, WarmCacheError> {
        let [val] = self.read_array::<1>()?;
        Ok(val)
    }

    fn read_bool(&mut self) -> Result<bool, WarmCacheError> {
        match self.read_u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(WarmCacheError::Corrupt),
        }
    }

    fn read_u32(&mut self) -> Result<u32, WarmCacheError> {
        Ok(u32::from_le_bytes(self.read_array::<4>()?))
    }

    fn read_u64(&mut self) -> Result<u64, WarmCacheError> {
        Ok(u64::from_le_bytes(self.read_array::<8>()?))
    }

    fn read_str(&mut self, scratch: &mut Vec<u8>) -> Result<Box<str>, WarmCacheError> {
        let Ok(slen) = usize::try_from(self.read_u32()?) else {
            return Err(WarmCacheError::LimitExceeded);
        };
        if slen > MAX_PATH_BYTES {
            return Err(WarmCacheError::LimitExceeded);
        }
        scratch.resize(slen, 0);
        self.read_body_exact(scratch)?;
        let text = std::str::from_utf8(scratch).map_err(|_| WarmCacheError::Corrupt)?;
        Ok(Box::from(text))
    }

    fn verify_trailing_checksum(mut self) -> Result<(), WarmCacheError> {
        let Some(next) = self.total_read.checked_add(CHECKSUM_BYTES) else {
            return Err(WarmCacheError::LimitExceeded);
        };
        if next > self.max_file_bytes {
            return Err(WarmCacheError::LimitExceeded);
        }
        let mut stored = [0_u8; CHECKSUM_BYTES];
        match self.inner.read_exact(&mut stored) {
            Ok(()) => self.total_read = next,
            Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => {
                return Err(WarmCacheError::Corrupt);
            }
            Err(_) => return Err(WarmCacheError::ReadIo),
        }
        let mut extra = [0_u8; 1];
        match self.inner.read(&mut extra) {
            Ok(0) => {}
            Ok(_) => {
                return Err(if self.total_read >= self.max_file_bytes {
                    WarmCacheError::LimitExceeded
                } else {
                    WarmCacheError::Corrupt
                });
            }
            Err(_) => return Err(WarmCacheError::ReadIo),
        }
        let computed: [u8; 32] = self.hasher.finalize().into();
        if stored != computed {
            return Err(WarmCacheError::Corrupt);
        }
        Ok(())
    }
}

struct HashingWriter<W> {
    inner: W,
    hasher: Sha256,
    written: usize,
    max_body_bytes: usize,
}

impl<W: Write> HashingWriter<W> {
    fn new(inner: W, max_body_bytes: usize) -> Self {
        Self {
            inner,
            hasher: Sha256::new(),
            written: 0,
            max_body_bytes,
        }
    }

    fn write_all(&mut self, bytes: &[u8]) -> Result<(), WarmCacheError> {
        let Some(next) = self.written.checked_add(bytes.len()) else {
            return Err(WarmCacheError::EncodingOverflow);
        };
        if next > self.max_body_bytes {
            return Err(WarmCacheError::LimitExceeded);
        }
        self.written = next;
        self.hasher.update(bytes);
        self.inner
            .write_all(bytes)
            .map_err(|_| WarmCacheError::WriteIo)
    }

    fn finish(mut self) -> Result<(), WarmCacheError> {
        let checksum: [u8; 32] = self.hasher.finalize().into();
        self.inner
            .write_all(&checksum)
            .map_err(|_| WarmCacheError::WriteIo)?;
        self.inner.flush().map_err(|_| WarmCacheError::WriteIo)
    }
}

fn validate_hit(
    rule: u32,
    start: u32,
    end: u32,
    file_len: u64,
    active_rule_count: usize,
) -> Result<(), WarmCacheError> {
    let Ok(rule_idx) = usize::try_from(rule) else {
        return Err(WarmCacheError::Corrupt);
    };
    if rule_idx >= active_rule_count {
        return Err(WarmCacheError::Corrupt);
    }
    if u64::from(start) > u64::from(end) || u64::from(end) > file_len {
        return Err(WarmCacheError::Corrupt);
    }
    Ok(())
}

fn decode_from_reader<R: Read>(
    source: R,
    known_file_len: Option<usize>,
    expected_fp: [u8; 32],
    active_rule_count: usize,
) -> Result<BTreeMap<CacheKey, CachedFile>, WarmCacheError> {
    if let Some(len) = known_file_len
        && len > MAX_FILE_BYTES
    {
        return Err(WarmCacheError::LimitExceeded);
    }
    let mut reader = HashingReader::new(source, MAX_FILE_BYTES);
    if &reader.read_array::<8>()? != MAGIC {
        return Err(WarmCacheError::Corrupt);
    }
    if reader.read_array::<32>()? != expected_fp {
        return Err(WarmCacheError::Corrupt);
    }
    let count_u64 = reader.read_u64()?;
    let Ok(count) = usize::try_from(count_u64) else {
        return Err(WarmCacheError::LimitExceeded);
    };
    if count > MAX_ENTRIES {
        return Err(WarmCacheError::LimitExceeded);
    }

    let mut entries = BTreeMap::new();
    let mut str_scratch = Vec::with_capacity(256);
    let mut hit_chunk = [0_u8; HIT_BYTES * HIT_CHUNK_COUNT];
    for _ in 0..count {
        let path = reader.read_str(&mut str_scratch)?;
        let len = reader.read_u64()?;
        let sha256 = reader.read_array::<32>()?;
        let executable = reader.read_bool()?;
        let readable = reader.read_bool()?;
        let module = reader.read_str(&mut str_scratch)?;
        let tag = reader.read_u8()?;
        let val = match tag {
            TAG_REJECTED => CachedFile::Rejected,
            TAG_HITS => {
                let Ok(hcount) = usize::try_from(reader.read_u32()?) else {
                    return Err(WarmCacheError::LimitExceeded);
                };
                if hcount > MAX_HITS_PER_FILE {
                    return Err(WarmCacheError::LimitExceeded);
                }
                let cap = match known_file_len {
                    Some(total) => {
                        let rem = total
                            .saturating_sub(reader.total_read)
                            .saturating_sub(CHECKSUM_BYTES);
                        hcount.min(rem / HIT_BYTES)
                    }
                    None => hcount.min(4096),
                };
                let mut hits = Vec::with_capacity(cap);
                let mut remaining = hcount;
                while remaining > 0 {
                    let batch = remaining.min(HIT_CHUNK_COUNT);
                    let slice = &mut hit_chunk[..batch * HIT_BYTES];
                    reader.read_body_exact(slice)?;
                    for raw_hit in slice.as_chunks::<HIT_BYTES>().0 {
                        let rule =
                            u32::from_le_bytes([raw_hit[0], raw_hit[1], raw_hit[2], raw_hit[3]]);
                        let start =
                            u32::from_le_bytes([raw_hit[4], raw_hit[5], raw_hit[6], raw_hit[7]]);
                        let end =
                            u32::from_le_bytes([raw_hit[8], raw_hit[9], raw_hit[10], raw_hit[11]]);
                        validate_hit(rule, start, end, len, active_rule_count)?;
                        hits.push((rule, start, end));
                    }
                    remaining -= batch;
                }
                CachedFile::Hits(Arc::from(hits))
            }
            _ => return Err(WarmCacheError::Corrupt),
        };
        let key = CacheKey {
            path,
            len,
            sha256,
            executable,
            readable,
            module,
        };
        if entries.insert(key, val).is_some() {
            return Err(WarmCacheError::DuplicateKey);
        }
    }
    reader.verify_trailing_checksum()?;
    Ok(entries)
}

#[cfg(test)]
fn decode(
    raw: &[u8],
    expected_fp: [u8; 32],
    active_rule_count: usize,
) -> Result<BTreeMap<CacheKey, CachedFile>, WarmCacheError> {
    decode_from_reader(raw, Some(raw.len()), expected_fp, active_rule_count)
}

fn validate_encoded_bounds(entries: &BTreeMap<CacheKey, CachedFile>) -> Result<(), WarmCacheError> {
    if entries.len() > MAX_ENTRIES {
        return Err(WarmCacheError::LimitExceeded);
    }
    let mut exact = MAGIC
        .len()
        .checked_add(32 + 8 + CHECKSUM_BYTES)
        .ok_or(WarmCacheError::EncodingOverflow)?;
    for (key, val) in entries {
        if key.path.len() > MAX_PATH_BYTES || key.module.len() > MAX_PATH_BYTES {
            return Err(WarmCacheError::LimitExceeded);
        }
        exact = exact
            .checked_add(4)
            .and_then(|v| v.checked_add(key.path.len()))
            .and_then(|v| v.checked_add(8 + 32 + 1 + 1 + 4))
            .and_then(|v| v.checked_add(key.module.len()))
            .and_then(|v| v.checked_add(1))
            .ok_or(WarmCacheError::EncodingOverflow)?;
        if let CachedFile::Hits(hits) = val {
            if hits.len() > MAX_HITS_PER_FILE {
                return Err(WarmCacheError::LimitExceeded);
            }
            exact = exact
                .checked_add(4)
                .and_then(|v| {
                    hits.len()
                        .checked_mul(HIT_BYTES)
                        .and_then(|w| v.checked_add(w))
                })
                .ok_or(WarmCacheError::EncodingOverflow)?;
        }
    }
    if exact > MAX_FILE_BYTES {
        return Err(WarmCacheError::LimitExceeded);
    }
    Ok(())
}

fn encode_to_writer<W: Write>(
    entries: &BTreeMap<CacheKey, CachedFile>,
    fingerprint: [u8; 32],
    active_rule_count: usize,
    sink: W,
) -> Result<(), WarmCacheError> {
    validate_encoded_bounds(entries)?;
    let mut out = HashingWriter::new(sink, MAX_FILE_BYTES.saturating_sub(CHECKSUM_BYTES));
    out.write_all(MAGIC)?;
    out.write_all(&fingerprint)?;
    let count = u64::try_from(entries.len()).map_err(|_| WarmCacheError::EncodingOverflow)?;
    out.write_all(&count.to_le_bytes())?;
    let mut hit_chunk = [0_u8; HIT_BYTES * HIT_CHUNK_COUNT];
    for (key, val) in entries {
        let plen = u32::try_from(key.path.len()).map_err(|_| WarmCacheError::EncodingOverflow)?;
        out.write_all(&plen.to_le_bytes())?;
        out.write_all(key.path.as_bytes())?;
        out.write_all(&key.len.to_le_bytes())?;
        out.write_all(&key.sha256)?;
        out.write_all(&[u8::from(key.executable), u8::from(key.readable)])?;
        let mlen = u32::try_from(key.module.len()).map_err(|_| WarmCacheError::EncodingOverflow)?;
        out.write_all(&mlen.to_le_bytes())?;
        out.write_all(key.module.as_bytes())?;
        match val {
            CachedFile::Rejected => out.write_all(&[TAG_REJECTED])?,
            CachedFile::Hits(hits) => {
                out.write_all(&[TAG_HITS])?;
                let hcount =
                    u32::try_from(hits.len()).map_err(|_| WarmCacheError::EncodingOverflow)?;
                out.write_all(&hcount.to_le_bytes())?;
                for chunk in hits.chunks(HIT_CHUNK_COUNT) {
                    let mut pos = 0;
                    for &(rule, start, end) in chunk {
                        validate_hit(rule, start, end, key.len, active_rule_count)?;
                        hit_chunk[pos..pos + 4].copy_from_slice(&rule.to_le_bytes());
                        hit_chunk[pos + 4..pos + 8].copy_from_slice(&start.to_le_bytes());
                        hit_chunk[pos + 8..pos + 12].copy_from_slice(&end.to_le_bytes());
                        pos += HIT_BYTES;
                    }
                    out.write_all(&hit_chunk[..pos])?;
                }
            }
        }
    }
    out.finish()
}

#[cfg(test)]
fn encode(
    entries: &BTreeMap<CacheKey, CachedFile>,
    fingerprint: [u8; 32],
    active_rule_count: usize,
) -> Result<Vec<u8>, WarmCacheError> {
    let mut out = Vec::new();
    encode_to_writer(entries, fingerprint, active_rule_count, &mut out)?;
    Ok(out)
}

fn load_streaming(
    file: &Path,
    fingerprint: [u8; 32],
    active_rule_count: usize,
) -> Result<(BTreeMap<CacheKey, CachedFile>, bool), WarmCacheError> {
    let handle = match File::open(file) {
        Ok(handle) => handle,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok((BTreeMap::new(), false)),
        Err(_) => return Err(WarmCacheError::ReadIo),
    };
    let known_len = match handle.metadata() {
        Ok(meta) => {
            let len_u64 = meta.len();
            let Ok(len) = usize::try_from(len_u64) else {
                return Err(WarmCacheError::LimitExceeded);
            };
            if len > MAX_FILE_BYTES {
                return Err(WarmCacheError::LimitExceeded);
            }
            Some(len)
        }
        Err(_) => None,
    };
    let reader = BufReader::with_capacity(STREAM_BUFFER_BYTES, handle);
    let entries = decode_from_reader(reader, known_len, fingerprint, active_rule_count)?;
    Ok((entries, true))
}

fn write_atomic_stream(
    dir: &Path,
    file: &Path,
    entries: &BTreeMap<CacheKey, CachedFile>,
    fingerprint: [u8; 32],
    active_rule_count: usize,
) -> Result<(), WarmCacheError> {
    validate_encoded_bounds(entries)?;
    if fs::create_dir_all(dir).is_err() {
        return Err(WarmCacheError::WriteIo);
    }
    let pid = std::process::id();
    let seq = TMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
    let file_name = file
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("cache");
    let tmp = dir.join(format!(".{file_name}.{pid}.{seq}.tmp"));
    let Ok(handle) = OpenOptions::new().write(true).create_new(true).open(&tmp) else {
        return Err(WarmCacheError::WriteIo);
    };
    let writer = BufWriter::with_capacity(STREAM_BUFFER_BYTES, handle);
    if let Err(err) = encode_to_writer(entries, fingerprint, active_rule_count, writer) {
        drop(fs::remove_file(&tmp));
        return Err(err);
    }
    if fs::rename(&tmp, file).is_err() {
        drop(fs::remove_file(&tmp));
        return Err(WarmCacheError::WriteIo);
    }
    Ok(())
}

impl WarmCache {
    pub(crate) fn disabled(active_rule_count: usize) -> Self {
        Self {
            entries: BTreeMap::new(),
            pending: BTreeMap::new(),
            file_path: None,
            fingerprint: [0_u8; 32],
            active_rule_count,
            dirty: false,
            loaded_from_disk: false,
        }
    }

    pub(crate) fn try_load(
        dir: Option<&Path>,
        fingerprint: [u8; 32],
        active_rule_count: usize,
    ) -> Result<Self, WarmCacheError> {
        let Some(dir) = dir else {
            return Ok(Self::disabled(active_rule_count));
        };
        let file_path = dir.join(format!("{}.ryocache", hex_digest(&fingerprint)));
        let (entries, loaded_from_disk) =
            load_streaming(&file_path, fingerprint, active_rule_count)?;
        Ok(Self {
            entries,
            pending: BTreeMap::new(),
            file_path: Some(file_path),
            fingerprint,
            active_rule_count,
            dirty: false,
            loaded_from_disk,
        })
    }

    #[inline]
    pub(crate) fn is_enabled(&self) -> bool {
        self.file_path.is_some()
    }

    #[inline]
    pub(crate) fn loaded_from_disk(&self) -> bool {
        self.loaded_from_disk
    }

    /// Drop in-memory snapshot entries once worker replay references have been collected, so
    /// replayed `Arc` payloads can be freed during publication before `try_flush` reloads disk.
    pub(crate) fn release_snapshot(&mut self) {
        self.entries.clear();
    }

    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.entries.len().saturating_add(self.pending.len())
    }

    #[inline]
    pub(crate) fn get(&self, key: &CacheKey) -> Option<&CachedFile> {
        self.pending.get(key).or_else(|| self.entries.get(key))
    }

    #[cfg(test)]
    #[inline]
    pub(crate) fn take(&mut self, key: &CacheKey) -> Option<CachedFile> {
        self.pending
            .remove(key)
            .or_else(|| self.entries.remove(key))
    }

    pub(crate) fn extend(&mut self, updates: Vec<(CacheKey, CachedFile)>) {
        if updates.is_empty() {
            return;
        }
        let mut updated_paths: BTreeSet<Box<str>> = BTreeSet::new();
        for (key, _) in &updates {
            updated_paths.insert(key.path.clone());
        }
        self.entries
            .retain(|existing, _| !updated_paths.contains(&existing.path));
        self.pending
            .retain(|existing, _| !updated_paths.contains(&existing.path));
        for (key, val) in updates {
            self.pending.insert(key, val);
        }
        let total = self.len();
        if total > MAX_ENTRIES {
            let mut excess = total.saturating_sub(MAX_ENTRIES);
            let stale_entries: Vec<CacheKey> = self
                .entries
                .keys()
                .filter(|existing| !updated_paths.contains(&existing.path))
                .take(excess)
                .cloned()
                .collect();
            for key in stale_entries {
                if self.entries.remove(&key).is_some() {
                    excess = excess.saturating_sub(1);
                }
            }
            if excess > 0 {
                let stale_pending: Vec<CacheKey> = self
                    .pending
                    .keys()
                    .filter(|existing| !updated_paths.contains(&existing.path))
                    .take(excess)
                    .cloned()
                    .collect();
                for key in stale_pending {
                    self.pending.remove(&key);
                }
            }
        }
        self.dirty = true;
    }

    pub(crate) fn try_flush(&mut self) -> Result<(), WarmCacheError> {
        if !self.dirty || self.pending.is_empty() {
            return Ok(());
        }
        let Some(file) = &self.file_path else {
            return Ok(());
        };
        let Some(dir) = file.parent() else {
            return Err(WarmCacheError::WriteIo);
        };
        let _lock = WarmCacheLockGuard::acquire(dir, file)?;
        // Release prior in-memory snapshot before loading latest on-disk table so two full
        // decoded snapshots are never resident simultaneously, and drain/move pending entries.
        self.entries.clear();
        let pending = std::mem::take(&mut self.pending);
        let (mut latest, _) = load_streaming(file, self.fingerprint, self.active_rule_count)?;
        let updated_paths: BTreeSet<Box<str>> =
            pending.keys().map(|key| key.path.clone()).collect();
        latest.retain(|existing, _| !updated_paths.contains(&existing.path));
        for (key, val) in pending {
            latest.insert(key, val);
        }
        if latest.len() > MAX_ENTRIES {
            let excess = latest.len().saturating_sub(MAX_ENTRIES);
            let stale: Vec<CacheKey> = latest
                .keys()
                .filter(|existing| !updated_paths.contains(&existing.path))
                .take(excess)
                .cloned()
                .collect();
            for key in stale {
                latest.remove(&key);
            }
        }
        write_atomic_stream(dir, file, &latest, self.fingerprint, self.active_rule_count)?;
        self.entries = latest;
        self.dirty = false;
        self.loaded_from_disk = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ryo_relations::description::types::{
        MultiValuedFields, RawNameNormalization, StringDecodedSource, SyntaxProperty,
        SyntaxPropertyMask,
    };

    fn sample_caps() -> ProviderCapabilities {
        ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::EMPTY.with(SyntaxProperty::StaticName),
            token_properties: SyntaxPropertyMask::EMPTY,
            static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
            string_decoded_source: StringDecodedSource::LocalSpan,
            multi_valued_fields: MultiValuedFields::EMPTY,
        }
    }

    fn sample_fp() -> [u8; 32] {
        pack_fingerprint(
            "python/ruff",
            "python:ruff_tree:target=Py310",
            sample_caps(),
            [7_u8; 32],
            std::iter::empty(),
            [("EXE001", "match n: token comment;")].into_iter(),
        )
    }

    #[test]
    fn rejects_corrupt_duplicate_oob_span_and_oob_rule_ordinal_and_handles_concurrent_flush() {
        let fp = sample_fp();
        let key = file_key("a.py", b"0123456789", false, true, "pkg.a");

        // Corrupt file fails try_load loudly instead of silently resetting.
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join(format!("{}.ryocache", hex_digest(&fp)));
        fs::write(&path, b"bad").expect("write corrupt");
        assert_eq!(
            WarmCache::try_load(Some(temp.path()), fp, 1).err(),
            Some(WarmCacheError::Corrupt)
        );
        fs::remove_file(&path).expect("clean corrupt");

        // Duplicate key fails decode.
        let mut raw = Vec::new();
        raw.extend_from_slice(MAGIC);
        raw.extend_from_slice(&fp);
        raw.extend_from_slice(&2_u64.to_le_bytes());
        for _ in 0..2 {
            raw.extend_from_slice(&4_u32.to_le_bytes());
            raw.extend_from_slice(b"a.py");
            raw.extend_from_slice(&key.len.to_le_bytes());
            raw.extend_from_slice(&key.sha256);
            raw.push(0);
            raw.push(1);
            raw.extend_from_slice(&5_u32.to_le_bytes());
            raw.extend_from_slice(b"pkg.a");
            raw.push(TAG_REJECTED);
        }
        let checksum: [u8; 32] = Sha256::digest(&raw).into();
        raw.extend_from_slice(&checksum);
        assert_eq!(decode(&raw, fp, 1), Err(WarmCacheError::DuplicateKey));

        // Out-of-bounds hit span fails encode.
        let mut bad_span_map = BTreeMap::new();
        bad_span_map.insert(key.clone(), CachedFile::Hits(Arc::from([(0, 0, 99)])));
        assert_eq!(encode(&bad_span_map, fp, 1), Err(WarmCacheError::Corrupt));

        // Out-of-bounds rule ordinal fails encode AND decode (even with valid SHA-256 checksum).
        let mut oob_rule_map = BTreeMap::new();
        oob_rule_map.insert(key.clone(), CachedFile::Hits(Arc::from([(1, 0, 4)])));
        assert_eq!(encode(&oob_rule_map, fp, 1), Err(WarmCacheError::Corrupt));

        let encoded_for_two_rules = encode(&oob_rule_map, fp, 2).expect("valid for 2 rules");
        fs::write(&path, &encoded_for_two_rules).expect("write oob rule cache");
        assert_eq!(
            WarmCache::try_load(Some(temp.path()), fp, 1).err(),
            Some(WarmCacheError::Corrupt)
        );
        fs::remove_file(&path).expect("clean oob rule cache");

        // Concurrent same-process writers must preserve the UNION of all disjoint keys.
        let barrier = std::sync::Barrier::new(6);
        std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for idx in 0..6 {
                let dir = temp.path().to_path_buf();
                let sync = &barrier;
                handles.push(scope.spawn(move || {
                    let mut cache = WarmCache::try_load(Some(&dir), fp, 1).expect("load");
                    // Synchronize all 6 writers on the same initial snapshot before flushing.
                    sync.wait();
                    let fk = file_key(&format!("f{idx}.py"), b"0123456789", false, true, "");
                    cache.extend(vec![(fk, CachedFile::Hits(Arc::from([(0, 0, 4)])))]);
                    cache.try_flush().expect("flush");
                }));
            }
            for handle in handles {
                handle.join().expect("join");
            }
        });
        let merged = WarmCache::try_load(Some(temp.path()), fp, 1).expect("merged load");
        assert!(merged.loaded_from_disk());
        assert_eq!(
            merged.len(),
            6,
            "concurrent writers must preserve union of all 6 disjoint entries"
        );
        for idx in 0..6 {
            let fk = file_key(&format!("f{idx}.py"), b"0123456789", false, true, "");
            assert_eq!(
                merged.get(&fk),
                Some(&CachedFile::Hits(Arc::from([(0, 0, 4)]))),
                "lost update: f{idx}.py missing after concurrent publication"
            );
        }
    }

    #[test]
    fn two_concurrent_writers_preserve_union_of_disjoint_keys() {
        let fp = sample_fp();
        let temp = tempfile::tempdir().expect("tempdir");
        let barrier = std::sync::Barrier::new(2);
        let key_a = file_key("alpha.py", b"0123456789", false, true, "pkg.alpha");
        let key_b = file_key("beta.py", b"abcdefghij", false, true, "pkg.beta");

        std::thread::scope(|scope| {
            let dir_a = temp.path().to_path_buf();
            let dir_b = temp.path().to_path_buf();
            let ka = key_a.clone();
            let kb = key_b.clone();
            let sync = &barrier;
            let h1 = scope.spawn(move || {
                let mut c = WarmCache::try_load(Some(&dir_a), fp, 1).expect("load a");
                sync.wait();
                c.extend(vec![(ka, CachedFile::Hits(Arc::from([(0, 1, 5)])))]);
                c.try_flush().expect("flush a");
            });
            let h2 = scope.spawn(move || {
                let mut c = WarmCache::try_load(Some(&dir_b), fp, 1).expect("load b");
                sync.wait();
                c.extend(vec![(kb, CachedFile::Hits(Arc::from([(0, 2, 6)])))]);
                c.try_flush().expect("flush b");
            });
            h1.join().expect("join a");
            h2.join().expect("join b");
        });

        let final_cache = WarmCache::try_load(Some(temp.path()), fp, 1).expect("final load");
        assert_eq!(final_cache.len(), 2);
        assert_eq!(
            final_cache.get(&key_a),
            Some(&CachedFile::Hits(Arc::from([(0, 1, 5)])))
        );
        assert_eq!(
            final_cache.get(&key_b),
            Some(&CachedFile::Hits(Arc::from([(0, 2, 6)])))
        );
    }

    #[test]
    fn toggling_executable_readability_module_target_or_caps_invalidates_cache() {
        let fp = sample_fp();
        let temp = tempfile::tempdir().expect("tempdir");
        let src = b"#!/usr/bin/env python3\nx = 1\n";

        let non_exec = file_key("script.py", src, false, true, "pkg.script");
        let exec = file_key("script.py", src, true, true, "pkg.script");
        let unreadable = file_key("script.py", src, false, false, "pkg.script");
        let different_mod = file_key("script.py", src, false, true, "other.script");

        assert_ne!(non_exec, exec);
        assert_ne!(non_exec, unreadable);
        assert_ne!(non_exec, different_mod);

        // Persist EXE001 hit for non-executable file.
        let mut cache = WarmCache::try_load(Some(temp.path()), fp, 1).expect("load");
        assert!(!cache.loaded_from_disk());
        cache.extend(vec![(
            non_exec.clone(),
            CachedFile::Hits(Arc::from([(0, 0, 22)])),
        )]);
        cache.try_flush().expect("flush");

        // Reload: same permissions hit, toggled executable bit misses!
        let reloaded = WarmCache::try_load(Some(temp.path()), fp, 1).expect("reload");
        assert!(reloaded.loaded_from_disk());
        assert_eq!(
            reloaded.get(&non_exec),
            Some(&CachedFile::Hits(Arc::from([(0, 0, 22)])))
        );
        assert_eq!(reloaded.get(&exec), None);
        assert_eq!(reloaded.get(&unreadable), None);
        assert_eq!(reloaded.get(&different_mod), None);

        // Changing Python target version / capabilities / binary digest changes pack fingerprint.
        let fp_py312 = pack_fingerprint(
            "python/ruff",
            "python:ruff_tree:target=Py312",
            sample_caps(),
            [7_u8; 32],
            std::iter::empty(),
            [("EXE001", "match n: token comment;")].into_iter(),
        );
        let fp_other_caps = pack_fingerprint(
            "python/ruff",
            "python:ruff_tree:target=Py310",
            ProviderCapabilities {
                supported_properties: SyntaxPropertyMask::EMPTY,
                ..sample_caps()
            },
            [7_u8; 32],
            std::iter::empty(),
            [("EXE001", "match n: token comment;")].into_iter(),
        );
        let fp_other_bin = pack_fingerprint(
            "python/ruff",
            "python:ruff_tree:target=Py310",
            sample_caps(),
            [8_u8; 32],
            std::iter::empty(),
            [("EXE001", "match n: token comment;")].into_iter(),
        );
        assert_ne!(fp, fp_py312);
        assert_ne!(fp, fp_other_caps);
        assert_ne!(fp, fp_other_bin);
    }

    #[test]
    fn streaming_flush_and_load_preserve_ryoe0003_format_and_reject_tampering() {
        let fp = sample_fp();
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join(format!("{}.ryocache", hex_digest(&fp)));

        // Build > HIT_CHUNK_COUNT hits (1,200 hits) plus a rejected file to span multiple chunks.
        let big_src = vec![b'a'; 20_000];
        let key_hits = file_key("big.py", &big_src, false, true, "pkg.big");
        let key_rej = file_key("bad.py", b"def (:", true, true, "pkg.bad");
        let many_hits: Arc<[(u32, u32, u32)]> = Arc::from(
            (0_u32..1_200_u32)
                .map(|i| (0, i * 10, i * 10 + 5))
                .collect::<Vec<_>>(),
        );

        let mut cache = WarmCache::try_load(Some(temp.path()), fp, 1).expect("cold load");
        cache.extend(vec![
            (key_hits.clone(), CachedFile::Hits(Arc::clone(&many_hits))),
            (key_rej.clone(), CachedFile::Rejected),
        ]);
        // Shared Arc allocation: cache.get() and post-flush cache.get() point to the exact same slice.
        match cache.get(&key_hits) {
            Some(CachedFile::Hits(stored)) => assert!(Arc::ptr_eq(stored, &many_hits)),
            other => panic!("expected Hits, got {other:?}"),
        }
        cache.try_flush().expect("streaming flush");
        assert!(cache.pending.is_empty(), "try_flush must drain pending");
        match cache.get(&key_hits) {
            Some(CachedFile::Hits(stored)) => assert!(Arc::ptr_eq(stored, &many_hits)),
            other => panic!("expected Hits after flush, got {other:?}"),
        }

        let on_disk = fs::read(&path).expect("read on disk");
        let mut expected_map = BTreeMap::new();
        expected_map.insert(key_hits.clone(), CachedFile::Hits(Arc::clone(&many_hits)));
        expected_map.insert(key_rej.clone(), CachedFile::Rejected);
        let expected_bytes = encode(&expected_map, fp, 1).expect("encode");
        assert_eq!(on_disk, expected_bytes);

        let mut reloaded = WarmCache::try_load(Some(temp.path()), fp, 1).expect("streaming load");
        assert_eq!(reloaded.len(), 2);
        assert_eq!(reloaded.take(&key_hits), Some(CachedFile::Hits(many_hits)));
        assert_eq!(reloaded.take(&key_rej), Some(CachedFile::Rejected));
        assert_eq!(reloaded.len(), 0);

        // Flip 1 bit in trailing checksum -> Corrupt.
        let mut bad_ck = on_disk.clone();
        let last = bad_ck.len() - 1;
        bad_ck[last] ^= 0x01;
        fs::write(&path, &bad_ck).expect("write bad checksum");
        assert_eq!(
            WarmCache::try_load(Some(temp.path()), fp, 1).err(),
            Some(WarmCacheError::Corrupt)
        );

        // Append 1 trailing byte past valid checksum -> Corrupt.
        let mut trailing = on_disk.clone();
        trailing.push(0);
        fs::write(&path, &trailing).expect("write trailing");
        assert_eq!(
            WarmCache::try_load(Some(temp.path()), fp, 1).err(),
            Some(WarmCacheError::Corrupt)
        );

        // Truncate 1 byte from checksum -> Corrupt.
        fs::write(&path, &on_disk[..on_disk.len() - 1]).expect("write truncated");
        assert_eq!(
            WarmCache::try_load(Some(temp.path()), fp, 1).err(),
            Some(WarmCacheError::Corrupt)
        );
    }
}

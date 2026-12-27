//! Packed content-addressed per-file warm cache for `e2e-shootout` warm-pass benchmarks.

use ryo_relations::description::types::ProviderCapabilities;
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, OpenOptions};
use std::hash::{Hash as _, Hasher};
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

const MAGIC: &[u8; 8] = b"RYOE0003";
const TAG_REJECTED: u8 = 0;
const TAG_HITS: u8 = 1;
const CHECKSUM_BYTES: usize = 32;
const HIT_BYTES: usize = 12;
const MAX_FILE_BYTES: usize = 1024 * 1024 * 1024;
const MAX_ENTRIES: usize = 262_144;
const MAX_HITS_PER_FILE: usize = 4_194_304;
const MAX_PATH_BYTES: usize = 65_536;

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
    Hits(Vec<(u32, u32, u32)>),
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
    file_path: Option<PathBuf>,
    fingerprint: [u8; 32],
    active_rule_count: usize,
    dirty: bool,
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

struct ByteReader<'a> {
    bytes: &'a [u8],
}

impl<'a> ByteReader<'a> {
    const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], WarmCacheError> {
        let Some((head, tail)) = self.bytes.split_at_checked(len) else {
            return Err(WarmCacheError::Corrupt);
        };
        self.bytes = tail;
        Ok(head)
    }

    fn take_array<const N: usize>(&mut self) -> Result<[u8; N], WarmCacheError> {
        let raw = self.take(N)?;
        let mut arr = [0_u8; N];
        arr.copy_from_slice(raw);
        Ok(arr)
    }

    fn take_u8(&mut self) -> Result<u8, WarmCacheError> {
        let [val] = self.take_array::<1>()?;
        Ok(val)
    }

    fn take_bool(&mut self) -> Result<bool, WarmCacheError> {
        match self.take_u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(WarmCacheError::Corrupt),
        }
    }

    fn take_u32(&mut self) -> Result<u32, WarmCacheError> {
        Ok(u32::from_le_bytes(self.take_array::<4>()?))
    }

    fn take_u64(&mut self) -> Result<u64, WarmCacheError> {
        Ok(u64::from_le_bytes(self.take_array::<8>()?))
    }

    fn take_str(&mut self) -> Result<&'a str, WarmCacheError> {
        let Ok(slen) = usize::try_from(self.take_u32()?) else {
            return Err(WarmCacheError::LimitExceeded);
        };
        if slen > MAX_PATH_BYTES {
            return Err(WarmCacheError::LimitExceeded);
        }
        let raw = self.take(slen)?;
        std::str::from_utf8(raw).map_err(|_| WarmCacheError::Corrupt)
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

fn decode(
    raw: &[u8],
    expected_fp: [u8; 32],
    active_rule_count: usize,
) -> Result<BTreeMap<CacheKey, CachedFile>, WarmCacheError> {
    if raw.len() > MAX_FILE_BYTES {
        return Err(WarmCacheError::LimitExceeded);
    }
    let Some(body_len) = raw.len().checked_sub(CHECKSUM_BYTES) else {
        return Err(WarmCacheError::Corrupt);
    };
    let Some((body, stored_checksum)) = raw.split_at_checked(body_len) else {
        return Err(WarmCacheError::Corrupt);
    };
    let computed: [u8; 32] = Sha256::digest(body).into();
    if stored_checksum != computed {
        return Err(WarmCacheError::Corrupt);
    }

    let mut reader = ByteReader::new(body);
    if reader.take(MAGIC.len())? != MAGIC {
        return Err(WarmCacheError::Corrupt);
    }
    if reader.take_array::<32>()? != expected_fp {
        return Err(WarmCacheError::Corrupt);
    }
    let count_u64 = reader.take_u64()?;
    let Ok(count) = usize::try_from(count_u64) else {
        return Err(WarmCacheError::LimitExceeded);
    };
    if count > MAX_ENTRIES {
        return Err(WarmCacheError::LimitExceeded);
    }

    let mut entries = BTreeMap::new();
    for _ in 0..count {
        let path = reader.take_str()?;
        let len = reader.take_u64()?;
        let sha256 = reader.take_array::<32>()?;
        let executable = reader.take_bool()?;
        let readable = reader.take_bool()?;
        let module = reader.take_str()?;
        let tag = reader.take_u8()?;
        let val = match tag {
            TAG_REJECTED => CachedFile::Rejected,
            TAG_HITS => {
                let Ok(hcount) = usize::try_from(reader.take_u32()?) else {
                    return Err(WarmCacheError::LimitExceeded);
                };
                if hcount > MAX_HITS_PER_FILE {
                    return Err(WarmCacheError::LimitExceeded);
                }
                let mut hits = Vec::with_capacity(hcount.min(4096));
                for _ in 0..hcount {
                    let rule = reader.take_u32()?;
                    let start = reader.take_u32()?;
                    let end = reader.take_u32()?;
                    validate_hit(rule, start, end, len, active_rule_count)?;
                    hits.push((rule, start, end));
                }
                CachedFile::Hits(hits)
            }
            _ => return Err(WarmCacheError::Corrupt),
        };
        let key = CacheKey {
            path: Box::from(path),
            len,
            sha256,
            executable,
            readable,
            module: Box::from(module),
        };
        if entries.insert(key, val).is_some() {
            return Err(WarmCacheError::DuplicateKey);
        }
    }
    if !reader.bytes.is_empty() {
        return Err(WarmCacheError::Corrupt);
    }
    Ok(entries)
}

fn encode(
    entries: &BTreeMap<CacheKey, CachedFile>,
    fingerprint: [u8; 32],
    active_rule_count: usize,
) -> Result<Vec<u8>, WarmCacheError> {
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

    let mut out = Vec::with_capacity(exact);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&fingerprint);
    let count = u64::try_from(entries.len()).map_err(|_| WarmCacheError::EncodingOverflow)?;
    out.extend_from_slice(&count.to_le_bytes());
    for (key, val) in entries {
        let plen = u32::try_from(key.path.len()).map_err(|_| WarmCacheError::EncodingOverflow)?;
        out.extend_from_slice(&plen.to_le_bytes());
        out.extend_from_slice(key.path.as_bytes());
        out.extend_from_slice(&key.len.to_le_bytes());
        out.extend_from_slice(&key.sha256);
        out.push(u8::from(key.executable));
        out.push(u8::from(key.readable));
        let mlen = u32::try_from(key.module.len()).map_err(|_| WarmCacheError::EncodingOverflow)?;
        out.extend_from_slice(&mlen.to_le_bytes());
        out.extend_from_slice(key.module.as_bytes());
        match val {
            CachedFile::Rejected => out.push(TAG_REJECTED),
            CachedFile::Hits(hits) => {
                out.push(TAG_HITS);
                let hcount =
                    u32::try_from(hits.len()).map_err(|_| WarmCacheError::EncodingOverflow)?;
                out.extend_from_slice(&hcount.to_le_bytes());
                for &(rule, start, end) in hits {
                    validate_hit(rule, start, end, key.len, active_rule_count)?;
                    out.extend_from_slice(&rule.to_le_bytes());
                    out.extend_from_slice(&start.to_le_bytes());
                    out.extend_from_slice(&end.to_le_bytes());
                }
            }
        }
    }
    let checksum: [u8; 32] = Sha256::digest(&out).into();
    out.extend_from_slice(&checksum);
    Ok(out)
}

fn read_bounded(file: &Path) -> Result<Option<Vec<u8>>, WarmCacheError> {
    let handle = match fs::File::open(file) {
        Ok(handle) => handle,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(WarmCacheError::ReadIo),
    };
    let take_limit = u64::try_from(MAX_FILE_BYTES)
        .ok()
        .and_then(|limit| limit.checked_add(1))
        .ok_or(WarmCacheError::LimitExceeded)?;
    let mut raw = Vec::new();
    let mut bounded = handle.take(take_limit);
    if bounded.read_to_end(&mut raw).is_err() {
        return Err(WarmCacheError::ReadIo);
    }
    if raw.len() > MAX_FILE_BYTES {
        return Err(WarmCacheError::LimitExceeded);
    }
    Ok(Some(raw))
}

fn write_atomic(dir: &Path, file: &Path, bytes: &[u8]) -> Result<(), WarmCacheError> {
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
    let Ok(mut handle) = OpenOptions::new().write(true).create_new(true).open(&tmp) else {
        return Err(WarmCacheError::WriteIo);
    };
    if handle.write_all(bytes).is_err() || handle.flush().is_err() {
        drop(handle);
        drop(fs::remove_file(&tmp));
        return Err(WarmCacheError::WriteIo);
    }
    drop(handle);
    if fs::rename(&tmp, file).is_err() {
        drop(fs::remove_file(&tmp));
        return Err(WarmCacheError::WriteIo);
    }
    Ok(())
}

impl WarmCache {
    pub(crate) fn try_load(
        dir: Option<&Path>,
        fingerprint: [u8; 32],
        active_rule_count: usize,
    ) -> Result<Self, WarmCacheError> {
        let Some(dir) = dir else {
            return Ok(Self {
                entries: BTreeMap::new(),
                file_path: None,
                fingerprint,
                active_rule_count,
                dirty: false,
            });
        };
        let file_path = dir.join(format!("{}.ryocache", hex_digest(&fingerprint)));
        let entries = match read_bounded(&file_path)? {
            None => BTreeMap::new(),
            Some(raw) => decode(&raw, fingerprint, active_rule_count)?,
        };
        Ok(Self {
            entries,
            file_path: Some(file_path),
            fingerprint,
            active_rule_count,
            dirty: false,
        })
    }

    #[inline]
    pub(crate) fn is_enabled(&self) -> bool {
        self.file_path.is_some()
    }

    #[inline]
    pub(crate) fn get(&self, key: &CacheKey) -> Option<&CachedFile> {
        self.entries.get(key)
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
        for (key, val) in updates {
            self.entries.insert(key, val);
        }
        if self.entries.len() > MAX_ENTRIES {
            let excess = self.entries.len().saturating_sub(MAX_ENTRIES);
            let stale: Vec<CacheKey> = self
                .entries
                .keys()
                .filter(|existing| !updated_paths.contains(&existing.path))
                .take(excess)
                .cloned()
                .collect();
            for key in stale {
                self.entries.remove(&key);
            }
        }
        self.dirty = true;
    }

    pub(crate) fn try_flush(&self) -> Result<(), WarmCacheError> {
        if !self.dirty {
            return Ok(());
        }
        let Some(file) = &self.file_path else {
            return Ok(());
        };
        let Some(dir) = file.parent() else {
            return Err(WarmCacheError::WriteIo);
        };
        let bytes = encode(&self.entries, self.fingerprint, self.active_rule_count)?;
        write_atomic(dir, file, &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ryo_relations::description::types::{
        MultiValuedFields, RawNameNormalization, SyntaxProperty, SyntaxPropertyMask,
    };

    fn sample_caps() -> ProviderCapabilities {
        ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::EMPTY.with(SyntaxProperty::StaticName),
            token_properties: SyntaxPropertyMask::EMPTY,
            static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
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
        bad_span_map.insert(key.clone(), CachedFile::Hits(vec![(0, 0, 99)]));
        assert_eq!(encode(&bad_span_map, fp, 1), Err(WarmCacheError::Corrupt));

        // Out-of-bounds rule ordinal fails encode AND decode (even with valid SHA-256 checksum).
        let mut oob_rule_map = BTreeMap::new();
        oob_rule_map.insert(key.clone(), CachedFile::Hits(vec![(1, 0, 4)]));
        assert_eq!(encode(&oob_rule_map, fp, 1), Err(WarmCacheError::Corrupt));

        let encoded_for_two_rules = encode(&oob_rule_map, fp, 2).expect("valid for 2 rules");
        fs::write(&path, &encoded_for_two_rules).expect("write oob rule cache");
        assert_eq!(
            WarmCache::try_load(Some(temp.path()), fp, 1).err(),
            Some(WarmCacheError::Corrupt)
        );
        fs::remove_file(&path).expect("clean oob rule cache");

        // Concurrent same-process writers succeed with unique temp files.
        std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for idx in 0..6 {
                let dir = temp.path().to_path_buf();
                handles.push(scope.spawn(move || {
                    let mut cache = WarmCache::try_load(Some(&dir), fp, 1).expect("load");
                    let fk = file_key(&format!("f{idx}.py"), b"0123456789", false, true, "");
                    cache.extend(vec![(fk, CachedFile::Hits(vec![(0, 0, 4)]))]);
                    cache.try_flush().expect("flush");
                }));
            }
            for handle in handles {
                handle.join().expect("join");
            }
        });
        assert!(WarmCache::try_load(Some(temp.path()), fp, 1).is_ok());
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
        cache.extend(vec![(non_exec.clone(), CachedFile::Hits(vec![(0, 0, 22)]))]);
        cache.try_flush().expect("flush");

        // Reload: same permissions hit, toggled executable bit misses!
        let reloaded = WarmCache::try_load(Some(temp.path()), fp, 1).expect("reload");
        assert_eq!(
            reloaded.get(&non_exec),
            Some(&CachedFile::Hits(vec![(0, 0, 22)]))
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
}

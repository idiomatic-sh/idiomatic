//! Temporary binary spill file used strictly for `e2e-shootout`'s canonical JSONL
//! external merge-sort on mega-hit corpora (e.g. 31.35M hits on `github-rest-api`).

use std::fmt;
use std::fs::File;
use std::io::{self, Write};
#[cfg(not(unix))]
use std::io::{Read as _, Seek as _, SeekFrom};
use std::sync::{Arc, Mutex};

const HIT_BYTES: usize = 12;
const HIT_CHUNK_COUNT: usize = 512;

/// Structured I/O and arithmetic failure inside the temporary hit-spill store.
enum SpillError {
    /// Failed to create the anonymous temporary spill file.
    Create(io::Error),
    /// Failed to clone the read handle for the spill file.
    CloneHandle(io::Error),
    /// Spill file read or seek failed.
    Read(io::Error),
    /// Spill file write failed.
    Write(io::Error),
    /// Spill offset or hit count exceeded representable integer bounds.
    Overflow,
    /// Internal spill lock was poisoned by a panicking thread.
    Poisoned,
    /// Caller callback aborted streaming traversal.
    Callback(String),
}

impl fmt::Display for SpillError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Create(err) => write!(f, "failed to create temporary hit spill file: {err}"),
            Self::CloneHandle(err) => write!(f, "failed to clone hit spill file handle: {err}"),
            Self::Read(err) => write!(f, "spill read failed: {err}"),
            Self::Write(err) => write!(f, "hit spill write failed: {err}"),
            Self::Overflow => f.write_str("hit spill offset or count overflow"),
            Self::Poisoned => f.write_str("hit spill lock poisoned"),
            Self::Callback(msg) => f.write_str(msg),
        }
    }
}

impl From<SpillError> for String {
    fn from(value: SpillError) -> Self {
        value.to_string()
    }
}

/// Pure decoder returning an iterator over `(rule, start, end)` tuples from a 12-byte-aligned slice.
fn decode_hit_chunk(raw: &[u8]) -> impl Iterator<Item = (u32, u32, u32)> + '_ {
    raw.as_chunks::<HIT_BYTES>().0.iter().map(|raw_hit| {
        let rule = u32::from_le_bytes([raw_hit[0], raw_hit[1], raw_hit[2], raw_hit[3]]);
        let start = u32::from_le_bytes([raw_hit[4], raw_hit[5], raw_hit[6], raw_hit[7]]);
        let end = u32::from_le_bytes([raw_hit[8], raw_hit[9], raw_hit[10], raw_hit[11]]);
        (rule, start, end)
    })
}

/// Reusable fixed-size stack encoder for 12-byte hit tuples.
struct HitChunkEncoder {
    buf: [u8; HIT_BYTES * HIT_CHUNK_COUNT],
}

impl HitChunkEncoder {
    const fn new() -> Self {
        Self {
            buf: [0_u8; HIT_BYTES * HIT_CHUNK_COUNT],
        }
    }

    fn encode(&mut self, chunk: &[(u32, u32, u32)]) -> &[u8] {
        let mut pos = 0;
        for &(rule, start, end) in chunk {
            self.buf[pos..pos + 4].copy_from_slice(&rule.to_le_bytes());
            self.buf[pos + 4..pos + 8].copy_from_slice(&start.to_le_bytes());
            self.buf[pos + 8..pos + 12].copy_from_slice(&end.to_le_bytes());
            pos += HIT_BYTES;
        }
        &self.buf[..pos]
    }
}

/// Reusable fixed-size stack decoder buffer for streaming chunks.
struct HitChunkDecoder {
    decoded: [(u32, u32, u32); HIT_CHUNK_COUNT],
}

impl HitChunkDecoder {
    const fn new() -> Self {
        Self {
            decoded: [(0_u32, 0_u32, 0_u32); HIT_CHUNK_COUNT],
        }
    }

    fn decode(&mut self, raw: &[u8], batch: usize) -> &[(u32, u32, u32)] {
        for (slot, hit) in self.decoded[..batch].iter_mut().zip(decode_hit_chunk(raw)) {
            *slot = hit;
        }
        &self.decoded[..batch]
    }
}

/// Thread-safe random-access reader over an anonymous temporary spill file.
struct RandomAccessFile {
    #[cfg(unix)]
    file: File,
    #[cfg(not(unix))]
    file: Mutex<File>,
}

impl RandomAccessFile {
    const fn new(file: File) -> Self {
        Self {
            #[cfg(unix)]
            file,
            #[cfg(not(unix))]
            file: Mutex::new(file),
        }
    }

    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), SpillError> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::FileExt as _;
            self.file
                .read_exact_at(buf, offset)
                .map_err(SpillError::Read)
        }
        #[cfg(not(unix))]
        {
            let mut guard = self.file.lock().map_err(|_| SpillError::Poisoned)?;
            guard
                .seek(SeekFrom::Start(offset))
                .map_err(SpillError::Read)?;
            guard.read_exact(buf).map_err(SpillError::Read)
        }
    }
}

/// Lightweight handle to a contiguous slice of little-endian `(rule, start, end)` hit tuples
/// stored in a temporary [`HitSpillStore`].
#[derive(Clone)]
pub(crate) struct DiskHitSlice {
    file: Arc<RandomAccessFile>,
    offset: u64,
    hit_count: u32,
}

impl fmt::Debug for DiskHitSlice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DiskHitSlice")
            .field("offset", &self.offset)
            .field("hit_count", &self.hit_count)
            .finish()
    }
}

impl DiskHitSlice {
    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.hit_count as usize
    }

    /// Read up to `max_hits` hits starting at `start_hit` into `out` (reusing `out`'s allocation).
    pub(crate) fn read_range(
        &self,
        start_hit: usize,
        out: &mut Vec<(u32, u32, u32)>,
        max_hits: usize,
    ) -> Result<usize, String> {
        self.read_range_inner(start_hit, out, max_hits)
            .map_err(String::from)
    }

    fn read_range_inner(
        &self,
        start_hit: usize,
        out: &mut Vec<(u32, u32, u32)>,
        max_hits: usize,
    ) -> Result<usize, SpillError> {
        let total = self.hit_count as usize;
        out.clear();
        if start_hit >= total || max_hits == 0 {
            return Ok(0);
        }
        let count = (total - start_hit).min(max_hits);
        let mut raw_buf = [0_u8; HIT_BYTES * HIT_CHUNK_COUNT];
        let mut remaining = count;
        let mut offset = self
            .offset
            .checked_add((start_hit as u64).saturating_mul(HIT_BYTES as u64))
            .ok_or(SpillError::Overflow)?;
        while remaining > 0 {
            let batch = remaining.min(HIT_CHUNK_COUNT);
            let byte_len = batch * HIT_BYTES;
            let slice = &mut raw_buf[..byte_len];
            self.file.read_exact_at(offset, slice)?;
            out.extend(decode_hit_chunk(slice));
            offset = offset
                .checked_add(byte_len as u64)
                .ok_or(SpillError::Overflow)?;
            remaining -= batch;
        }
        Ok(count)
    }

    /// Decode all hits in this slice into `out` using a fixed stack buffer.
    pub(crate) fn decode_into(&self, out: &mut Vec<(u32, u32, u32)>) -> Result<(), String> {
        self.decode_into_inner(out).map_err(String::from)
    }

    fn decode_into_inner(&self, out: &mut Vec<(u32, u32, u32)>) -> Result<(), SpillError> {
        let hcount = usize::try_from(self.hit_count).map_err(|_| SpillError::Overflow)?;
        out.clear();
        out.reserve(hcount);
        let mut hit_chunk = [0_u8; HIT_BYTES * HIT_CHUNK_COUNT];
        let mut remaining = hcount;
        let mut offset = self.offset;
        while remaining > 0 {
            let batch = remaining.min(HIT_CHUNK_COUNT);
            let byte_len = batch * HIT_BYTES;
            let slice = &mut hit_chunk[..byte_len];
            self.file.read_exact_at(offset, slice)?;
            out.extend(decode_hit_chunk(slice));
            offset = offset
                .checked_add(byte_len as u64)
                .ok_or(SpillError::Overflow)?;
            remaining -= batch;
        }
        Ok(())
    }

    /// Stream decoded hits in fixed stack-sized chunks without allocating a full hit vector.
    pub(crate) fn for_each_chunk(
        &self,
        f: impl FnMut(&[(u32, u32, u32)]) -> Result<(), String>,
    ) -> Result<(), String> {
        self.for_each_chunk_inner(f).map_err(String::from)
    }

    fn for_each_chunk_inner(
        &self,
        mut f: impl FnMut(&[(u32, u32, u32)]) -> Result<(), String>,
    ) -> Result<(), SpillError> {
        let hcount = usize::try_from(self.hit_count).map_err(|_| SpillError::Overflow)?;
        let mut raw_buf = [0_u8; HIT_BYTES * HIT_CHUNK_COUNT];
        let mut decoder = HitChunkDecoder::new();
        let mut remaining = hcount;
        let mut offset = self.offset;
        while remaining > 0 {
            let batch = remaining.min(HIT_CHUNK_COUNT);
            let byte_len = batch * HIT_BYTES;
            let slice = &mut raw_buf[..byte_len];
            self.file.read_exact_at(offset, slice)?;
            let chunk = decoder.decode(slice, batch);
            f(chunk).map_err(SpillError::Callback)?;
            offset = offset
                .checked_add(byte_len as u64)
                .ok_or(SpillError::Overflow)?;
            remaining -= batch;
        }
        Ok(())
    }
}

/// Thread-safe temporary binary spill file holding raw `(rule, start, end)` hit slices so
/// high-hit corpora never retain all hits in RAM simultaneously during canonical JSONL hashing.
pub(crate) struct HitSpillStore {
    writer: Mutex<(File, u64)>,
    reader: Arc<RandomAccessFile>,
}

impl HitSpillStore {
    pub(crate) fn new() -> Result<Self, String> {
        Self::new_inner().map_err(String::from)
    }

    fn new_inner() -> Result<Self, SpillError> {
        let write_file = tempfile::tempfile().map_err(SpillError::Create)?;
        let read_file = write_file.try_clone().map_err(SpillError::CloneHandle)?;
        Ok(Self {
            writer: Mutex::new((write_file, 0)),
            reader: Arc::new(RandomAccessFile::new(read_file)),
        })
    }

    /// Append a hit slice to the temporary spill file and return its [`DiskHitSlice`] handle.
    pub(crate) fn append_hits(&self, hits: &[(u32, u32, u32)]) -> Result<DiskHitSlice, String> {
        self.append_hits_inner(hits).map_err(String::from)
    }

    fn append_hits_inner(&self, hits: &[(u32, u32, u32)]) -> Result<DiskHitSlice, SpillError> {
        let hit_count = u32::try_from(hits.len()).map_err(|_| SpillError::Overflow)?;
        let mut guard = self.writer.lock().map_err(|_| SpillError::Poisoned)?;
        let start_offset = guard.1;
        let mut encoder = HitChunkEncoder::new();
        for chunk in hits.chunks(HIT_CHUNK_COUNT) {
            let bytes = encoder.encode(chunk);
            guard.0.write_all(bytes).map_err(SpillError::Write)?;
            guard.1 = guard
                .1
                .checked_add(bytes.len() as u64)
                .ok_or(SpillError::Overflow)?;
        }
        Ok(DiskHitSlice {
            file: Arc::clone(&self.reader),
            offset: start_offset,
            hit_count,
        })
    }
}

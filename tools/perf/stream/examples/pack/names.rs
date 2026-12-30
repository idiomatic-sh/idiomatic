//! Keep one window of decoded names per open sibling sequence. Each indexed
//! name is wholly inside the window or wholly in the anonymous file.
use hashbrown::{DefaultHashBuilder, HashTable};
use std::cmp::Ordering;
use std::fs::File;
use std::hash::BuildHasher;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::ops::Range;

const WINDOW: usize = 256 * 1024;

struct Name {
    hash: u64,
    offset: usize,
}

#[derive(Default)]
pub struct History {
    keys: HashTable<Name>,
    last: Option<Range<usize>>,
    text: Vec<u8>,
    base: usize,
    origin: usize,
    file: Option<File>,
}

impl History {
    pub fn watermark(&self) -> usize {
        self.base + self.text.len()
    }
    /// The first byte of a nonempty interned record is a stable identity,
    /// including after a spill or a collision in the hash table.
    pub fn intern(&mut self, key: &str, hash: &DefaultHashBuilder) -> io::Result<usize> {
        if key.is_empty() {
            return Err(io::Error::other("empty interned record"));
        }
        self.advance(key, true, hash)?;
        Ok(self.origin)
    }
    pub fn advance(
        &mut self,
        key: &str,
        distinct: bool,
        hash: &DefaultHashBuilder,
    ) -> io::Result<(bool, Option<Ordering>)> {
        let order = self
            .last
            .take()
            .map(|at| key.as_bytes().cmp(&self.text[at]));
        if !distinct {
            self.text.clear();
            self.text.shrink_to(4096.max(key.len()));
            self.text.extend_from_slice(key.as_bytes());
            self.last = Some(0..key.len());
            return Ok((false, order));
        }
        let hash = hash.hash_one(key);
        let mut seen = false;
        for name in self.keys.iter_hash(hash) {
            if name.hash != hash {
                continue;
            }
            let begin = name.offset;
            if begin < self.base {
                if self.archived_equal(begin, key)? {
                    // Keep the immediate predecessor in the window. The index
                    // still refers to its first occurrence.
                    self.origin = begin;
                    seen = true;
                    break;
                }
            } else {
                let record = begin - self.base;
                let start = record + size_of::<usize>();
                let end = start + key.len();
                if self.text[record..start] == key.len().to_le_bytes()
                    && self.text[start..end] == *key.as_bytes()
                {
                    self.origin = begin;
                    self.last = Some(start..end);
                    return Ok((true, order));
                }
            }
        }
        if self.text.len() >= WINDOW {
            self.spill()?;
        }
        // Length travels with the bytes. A retained key needs only its hash
        // and byte offset, even when the archive grows past four GiB.
        let offset = self.watermark();
        self.text.extend_from_slice(&key.len().to_le_bytes());
        let start = self.text.len();
        self.text.extend_from_slice(key.as_bytes());
        self.last = Some(start..self.text.len());
        if !seen {
            self.origin = offset;
            self.keys
                .insert_unique(hash, Name { hash, offset }, |n| n.hash);
        }
        Ok((seen, order))
    }

    #[cold]
    fn archived_equal(&self, begin: usize, key: &str) -> io::Result<bool> {
        let mut file = self
            .file
            .as_ref()
            .ok_or_else(|| io::Error::other("missing name data"))?;
        file.seek(SeekFrom::Start(begin as u64))?;
        let mut length = [0; size_of::<usize>()];
        file.read_exact(&mut length)?;
        if usize::from_le_bytes(length) != key.len() {
            return Ok(false);
        }
        let mut buf = [0; 8192];
        for part in key.as_bytes().chunks(buf.len()) {
            file.read_exact(&mut buf[..part.len()])?;
            if part != &buf[..part.len()] {
                return Ok(false);
            }
        }
        Ok(true)
    }

    #[cold]
    fn spill(&mut self) -> io::Result<()> {
        let file = match self.file.as_mut() {
            Some(file) => {
                file.seek(SeekFrom::End(0))?;
                file
            }
            None => self.file.insert(tempfile::tempfile()?),
        };
        file.write_all(&self.text)?;
        self.base += self.text.len();
        self.text.clear();
        self.text.shrink_to(WINDOW);
        Ok(())
    }

    pub fn close(&mut self) {
        self.file = None;
        self.base = 0;
        self.last = None;
        self.keys.clear();
        self.keys.shrink_to(256, |n| n.hash);
        self.text.clear();
        self.text.shrink_to(4096);
    }
}

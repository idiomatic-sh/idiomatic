//! Order committed spans before formatting JSONL. Keep one prefix per rule
//! and file. Only the two offsets vary in the sorted runs for that prefix.
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::sync::Mutex;
use stream_proof::interface::Span;
use stream_proof::outbound::findings::adapters::journal::Records;
use tempfile::SpooledTempFile;

const LIMIT: usize = 32 * 1024;
const PAGE: usize = 64;
// Two u64 decimals plus the seven bytes of `,"end":` and the closing brace.
// Keep the delimiters in the sort key. For example, "12}" follows "123}".
// The last byte holds the length, after the zero-padded JSON suffix.
type Row = [u8; 49];

struct Run {
    prefix: Vec<u8>,
    offset: u64,
    left: usize,
    pos: usize,
}

pub struct Runs {
    tape: SpooledTempFile,
    index: Vec<Run>,
    end: u64,
}

impl Runs {
    pub fn new() -> Self {
        Self {
            tape: tempfile::spooled_tempfile(256 * 1024),
            index: Vec::new(),
            end: 0,
        }
    }

    fn append(&mut self, group: Group) -> io::Result<()> {
        self.tape.write_all(group.rows.as_flattened())?;
        self.index.push(Run {
            prefix: group.prefix,
            offset: self.end,
            left: group.rows.len(),
            pos: PAGE,
        });
        self.end += std::mem::size_of_val(group.rows.as_slice()) as u64;
        Ok(())
    }

    pub fn publish(mut self, writer: impl Write) -> io::Result<()> {
        let mut merge = Merge {
            tape: self.tape,
            writer,
            pages: Vec::new(),
            heap: BinaryHeap::new(),
        };
        self.index.sort_unstable_by(|a, b| a.prefix.cmp(&b.prefix));
        for group in self.index.chunk_by_mut(|a, b| a.prefix == b.prefix) {
            merge.drain(group)?;
        }
        merge.writer.flush()
    }
}

/// Merge only runs sharing one output prefix. The read windows are reused
/// for the next group, including when several files finish out of order.
struct Merge<W> {
    writer: W,
    tape: SpooledTempFile,
    pages: Vec<[Row; PAGE]>,
    heap: BinaryHeap<Reverse<(Row, usize)>>,
}

impl<W: Write> Merge<W> {
    fn drain(&mut self, runs: &mut [Run]) -> io::Result<()> {
        self.pages.resize(runs.len(), [[0; 49]; PAGE]);
        for (id, run) in runs.iter_mut().enumerate() {
            self.advance(id, run)?;
        }
        while let Some(Reverse((row, id))) = self.heap.pop() {
            self.writer.write_all(&runs[id].prefix)?;
            self.writer.write_all(&row[..usize::from(row[48])])?;
            self.writer.write_all(b"\n")?;
            self.advance(id, &mut runs[id])?;
        }
        Ok(())
    }

    fn advance(&mut self, id: usize, run: &mut Run) -> io::Result<()> {
        if run.left == 0 {
            return Ok(());
        }
        let page = &mut self.pages[id];
        if run.pos == PAGE {
            run.pos = PAGE - run.left.min(PAGE);
            let bytes = page[run.pos..].as_flattened_mut();
            self.tape.seek(SeekFrom::Start(run.offset))?;
            self.tape.read_exact(bytes)?;
            run.offset += bytes.len() as u64;
        }
        run.left -= 1;
        self.heap.push(Reverse((page[run.pos], id)));
        run.pos += 1;
        Ok(())
    }
}

struct Group {
    prefix: Vec<u8>,
    rows: Vec<Row>,
}

impl Group {
    fn new(rule: &str, file: &str) -> Self {
        let prefix = [
            br#"{"rule":"#.as_slice(),
            rule.as_bytes(),
            br#","file":"#,
            file.as_bytes(),
            br#","start":"#,
        ]
        .concat();
        Self {
            prefix,
            rows: Vec::new(),
        }
    }
    fn seal(&mut self) {
        self.rows.sort_unstable();
    }
}

/// Only sealed documents reach this sink. Workers sort their own spans
/// without holding the tape lock. Every row retains its multiplicity.
pub struct Batch<'a> {
    runs: &'a Mutex<Runs>,
    groups: Vec<Option<Group>>,
    len: usize,
}

impl<'a> Batch<'a> {
    pub fn new(runs: &'a Mutex<Runs>) -> Self {
        Self {
            runs,
            groups: Vec::new(),
            len: 0,
        }
    }

    pub fn flush(&mut self) -> io::Result<()> {
        if self.len == 0 {
            return Ok(());
        }
        self.groups.iter_mut().flatten().for_each(Group::seal);
        let mut runs = self
            .runs
            .lock()
            .map_err(|_| io::Error::other("output panicked"))?;
        for group in self.groups.drain(..).flatten() {
            runs.append(group)?;
        }
        self.len = 0;
        Ok(())
    }
}

impl Records for &mut Batch<'_> {
    fn emit(&mut self, id: usize, rule: &str, file: &str, span: Span) -> io::Result<()> {
        if self.len == LIMIT {
            self.flush()?;
        }
        if id >= self.groups.len() {
            self.groups.resize_with(id + 1, || None);
        }
        let group = self.groups[id].get_or_insert_with(|| Group::new(rule, file));
        let mut row = [0; 49];
        let mut suffix = &mut row[..48];
        write!(suffix, r#"{},"end":{}}}"#, span.start, span.end)?;
        row[48] = (48 - suffix.len()) as u8;
        group.rows.push(row);
        self.len += 1;
        Ok(())
    }
}

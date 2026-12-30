use crate::interface::{FindingsOutboundPort, Group, Span};
use std::io::{self, BufReader, BufWriter, Read, Seek, Write};
use std::path::Path;
use tempfile::{self, SpooledTempFile};

/// Committed facts only. Labels and paths are already JSON-quoted.
pub trait Records {
    fn emit(&mut self, id: usize, rule: &str, file: &str, span: Span) -> io::Result<()>;
}

impl<W: Write> Records for W {
    fn emit(&mut self, _: usize, rule: &str, file: &str, span: Span) -> io::Result<()> {
        writeln!(
            self,
            r#"{{"rule":{rule},"file":{file},"start":{},"end":{}}}"#,
            span.start, span.end
        )
    }
}

/// Fixed-width records. No source bytes or decoded join values cross this port.
pub struct JournalAdapter<W> {
    staged: BufWriter<SpooledTempFile>,
    output: W,
    file: String,
    approved: Vec<bool>,
    records: usize,
}

impl<W: Records> JournalAdapter<W> {
    pub fn new(output: W, path: &Path) -> io::Result<Self> {
        Ok(Self {
            staged: BufWriter::new(tempfile::spooled_tempfile(256 * 1024)),
            output,
            file: serde_json::to_string(path)?,
            approved: vec![true], // group zero is unconditional
            records: 0,
        })
    }
}

impl<W: Records> FindingsOutboundPort for JournalAdapter<W> {
    fn reserve(&mut self) -> io::Result<Group> {
        let id = u32::try_from(self.approved.len()).map_err(io::Error::other)?;
        self.approved.push(false);
        Ok(Group(id))
    }

    fn approve(&mut self, group: Group) {
        self.approved[group.0 as usize] = true;
    }

    fn stage(&mut self, query: u32, span: Span, group: Option<Group>) -> io::Result<()> {
        self.staged.write_all(&query.to_le_bytes())?;
        self.staged
            .write_all(&group.map_or(0, |g| g.0).to_le_bytes())?;
        self.staged.write_all(&span.start.to_le_bytes())?;
        self.staged.write_all(&span.end.to_le_bytes())?;
        self.records += 1;
        Ok(())
    }

    fn commit<'a>(
        mut self,
        admitted: &[bool],
        rules: &[&str],
        outputs: impl Fn(usize) -> &'a [u32],
    ) -> io::Result<()> {
        if self.records == 0 || !admitted.iter().any(|&ok| ok) {
            return Ok(());
        }
        self.staged.rewind()?;
        let mut input = BufReader::new(self.staged.into_inner().map_err(|e| e.into_error())?);
        let labels = rules
            .iter()
            .map(serde_json::to_string)
            .collect::<Result<Vec<_>, _>>()?;
        let mut id = [0; 4];
        let mut group = [0; 4];
        let mut start = [0; 8];
        let mut end = [0; 8];
        for _ in 0..self.records {
            input.read_exact(&mut id)?;
            input.read_exact(&mut group)?;
            input.read_exact(&mut start)?;
            input.read_exact(&mut end)?;
            let query = u32::from_le_bytes(id) as usize;
            if !self.approved[u32::from_le_bytes(group) as usize] {
                continue;
            }
            let start = u64::from_le_bytes(start);
            let end = u64::from_le_bytes(end);
            outputs(query)
                .iter()
                .copied()
                .map(|rule| rule as usize)
                .filter(|&rule| admitted[rule])
                .try_for_each(|rule| {
                    self.output
                        .emit(rule, &labels[rule], &self.file, Span { start, end })
                })?;
        }
        Ok(())
    }
}

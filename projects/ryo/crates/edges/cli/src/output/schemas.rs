// the `--json` document of rows is written one row at a time: its frame is the fixed bytes below, and each value inside it is written by `serde_json`
//! The shape of the data this output does not control: each wire shape is a `<Name>Schema`, its
//! conversion into or from the workflow's types is explicit, and each refusal is a
//! `<Name>SchemaError`.
use super::{CellDisplayServicePort, ReportWriterServicePort, RowWriter};
use crate::output::render::types::{Document, RenderPoint};
use instrumentation::Instruments;
use ryo_query::inbound::use_cases::query::types::{
    QueryCell as Cell, QueryNodeFile as NodeFile, QuerySlot as Slot, RunReport,
    UnreadFile as Unread,
};
use ryo_relations::cells::types::Locatedness;
use ryo_relations::row_writer::types::ReportText;
use ryo_table::table::types::RowCount;
use serde::ser::SerializeStruct as _;
use serde::{Serialize, Serializer};
use std::fmt::{Display, Formatter, Result as FmtResult, Write as _};
use std::io::{Error as IoError, Result as IoResult, Write as _};

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Between the cells of a line of text.
pub(super) const TAB_STR: &str = "\t";
/// Before each line of text after the headings.
pub(super) const NEWLINE_STR: &str = "\n";
/// Before the name of a file nothing read, in text.
pub(super) const UNREAD_LINE_STR: &str = "\nunread ";
/// Opens the document.
const OBJECT_OPEN: &[u8] = b"{";
/// Ends the key of a member of the document, before its value.
const KEY_END: &[u8] = b":";
/// Between two rows, and between two cells of a row.
const COMMA: &[u8] = b",";
/// Opens a row of the document, and the list of rows.
const ROW_OPEN: &[u8] = b"[";
/// Ends a row of the document, and the rows.
const CLOSE: &[u8] = b"]";
/// Ends the document.
const DOCUMENT_CLOSE: &[u8] = b"}\n";
/// Between a path and why it was not read.
const COLON: &str = ": ";
/// Between a node's file path and its node position when printed.
const NODE_SEPARATOR: &str = "#";
/// After the rows of a cut answer, once its count has been written.
pub(super) const ROWS_WORD_STR: &str = " rows; showing ";
/// Ends the line that says how many rows were shown.
pub(super) const MORE_STR: &str = ". Use --limit <n> for more.";

/// A key of the JSON document, written as `serde_json` writes its name.
#[derive(Clone, Copy, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum JsonKeySchema {
    /// The headings.
    Columns,
    /// The rows.
    Rows,
    /// The files nothing read.
    Unread,
    /// How many rows the answer has.
    Count,
    /// How many rows were shown.
    Shown,
}

/// A typed cell slot as the command line prints it, the one place a cell becomes text or JSON.
///
/// As text: a file and a symbol as they are, a number in decimal, a flag as `true`/`false`, a node
/// as its numeric identity, a span as its two ends (`unlocated` when absent), and `Slot::Nothing`
/// as nothing.
///
/// As JSON: a file, symbol, flag, or node as a string, a number as an integer, a located span as
/// `{"start":…,"end":…}`, and `Slot::Nothing` or an absent span as `null`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CellSchema<'a, C> {
    /// Slot being encoded.
    slot: &'a Slot,
    /// Codec selected by the command's composition root.
    cells: &'a C,
}

impl<'a, C> From<(&'a Slot, &'a C)> for CellSchema<'a, C> {
    fn from((slot, cells): (&'a Slot, &'a C)) -> Self {
        Self { slot, cells }
    }
}

impl<C: CellDisplayServicePort> Display for CellSchema<'_, C> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self.slot {
            Slot::Value(Cell::File(path)) => f.write_str(path.as_ref()),
            Slot::Value(Cell::Symbol(text)) => f.write_str(text.as_ref()),
            Slot::Value(Cell::Number(number)) => write!(f, "{}", number.0),
            Slot::Value(Cell::Flag(flag)) => write!(f, "{flag}"),
            Slot::Value(Cell::Node(node)) => match &node.file {
                NodeFile::Known(path) => {
                    f.write_str(path.as_ref())?;
                    f.write_str(NODE_SEPARATOR)?;
                    write!(f, "{}", u32::from(self.cells.node_position(node.id)))
                }
                NodeFile::Unknown => write!(f, "{}", u64::from(node.id)),
            },
            Slot::Value(Cell::Span(span)) if self.cells.location(*span) == Locatedness::Absent => {
                f.write_str(ReportText::UNLOCATED.into())
            }
            Slot::Value(Cell::Span(span)) => {
                write!(f, "{}..{}", u32::from(span.start), u32::from(span.end))
            }
            Slot::Nothing => Ok(()),
        }
    }
}

impl<C: CellDisplayServicePort> Serialize for CellSchema<'_, C> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self.slot {
            Slot::Value(Cell::File(path)) => serializer.serialize_str(path.as_ref()),
            Slot::Value(Cell::Symbol(text)) => serializer.serialize_str(text.as_ref()),
            Slot::Value(Cell::Number(number)) => serializer.serialize_i64(number.0),
            Slot::Value(Cell::Flag(flag)) => serializer.serialize_str(&flag.to_string()),
            Slot::Value(Cell::Node(_)) => serializer.serialize_str(&self.to_string()),
            Slot::Value(Cell::Span(span)) if self.cells.location(*span) == Locatedness::Located => {
                let mut ends = serializer.serialize_struct("Span", 2_usize)?;
                ends.serialize_field("start", &u32::from(span.start))?;
                ends.serialize_field("end", &u32::from(span.end))?;
                ends.end()
            }
            Slot::Value(Cell::Span(_)) | Slot::Nothing => serializer.serialize_none(),
        }
    }
}

/// Wire-format JSON document view over a completed [`RunReport`].
struct ReportSchema<'a, C> {
    /// Finished report being serialized.
    report: &'a RunReport,
    /// Cell codec used to format nodes and spans.
    cells: &'a C,
}

impl<'a, C> From<(&'a RunReport, &'a C)> for ReportSchema<'a, C> {
    fn from((report, cells): (&'a RunReport, &'a C)) -> Self {
        Self { report, cells }
    }
}

impl<C: CellDisplayServicePort> ReportSchema<'_, C> {
    /// Serializes `self.report` into one compact UTF-8 JSON document before delivery.
    ///
    /// # Errors
    /// Returns any JSON serialization or UTF-8 conversion failure.
    fn encode_json(&self) -> IoResult<String> {
        let mut out = Vec::new();
        self.write_json(&mut out)?;
        String::from_utf8(out).map_err(|error| IoError::other(error.to_string()))
    }

    /// Writes `self.report` as one compact JSON document into an in-memory buffer.
    fn write_json(&self, out: &mut Vec<u8>) -> IoResult<()> {
        let names: Vec<&str> = self.report.columns.iter().map(AsRef::as_ref).collect();
        let unread_lines: Vec<String> = self.report.unread.iter().map(unread_line).collect();
        out.write_all(OBJECT_OPEN)?;
        write_key(out, JsonKeySchema::Columns)?;
        serde_json::to_writer(&mut *out, &names)?;
        out.write_all(COMMA)?;
        write_key(out, JsonKeySchema::Rows)?;
        out.write_all(ROW_OPEN)?;
        for (row_index, row) in self.report.rows.iter().enumerate() {
            if row_index > 0_usize {
                out.write_all(COMMA)?;
            }
            out.write_all(ROW_OPEN)?;
            for (cell_index, slot) in row.cells.iter().enumerate() {
                if cell_index > 0_usize {
                    out.write_all(COMMA)?;
                }
                serde_json::to_writer(&mut *out, &CellSchema::from((slot, self.cells)))?;
            }
            out.write_all(CLOSE)?;
        }
        out.write_all(CLOSE)?;
        out.write_all(COMMA)?;
        write_key(out, JsonKeySchema::Count)?;
        out.write_all(usize::from(self.report.total).to_string().as_bytes())?;
        out.write_all(COMMA)?;
        write_key(out, JsonKeySchema::Shown)?;
        out.write_all(usize::from(self.report.shown).to_string().as_bytes())?;
        out.write_all(COMMA)?;
        write_key(out, JsonKeySchema::Unread)?;
        serde_json::to_writer(&mut *out, &unread_lines)?;
        out.write_all(DOCUMENT_CLOSE)
    }
}

/// Wire-format streaming phase for incremental row-by-row or buffered whole-document encoding.
enum ReportPhaseSchema {
    /// Initial unpulled state; starts `cli.render.rows` lazily only when a chunk is demanded.
    Start(Document),
    /// Emit one complete buffered JSON document.
    WholeJson,
    /// Emit the TSV header row.
    Header,
    /// Emit the TSV row at the given index.
    Row(usize),
    /// Emit the truncation summary if `shown < total`.
    Summary,
    /// Emit the unread file entry at the given index.
    Unread(usize),
    /// Emit the trailing newline for TSV output.
    TrailingNewline,
    /// Encoding finished.
    Done,
}

/// Lazy pull-based wire-format report stream keeping the `cli.render.rows` span balanced even when
/// delivery stops early on write/flush failure, and doing zero work when dropped unpulled (`--quiet`).
struct ReportStreamSchema<'a, C, I: Instruments> {
    /// Cell codec used to format nodes and spans.
    cells: &'a C,
    /// Instrumentation kit whose `cli.render.rows` span is closed on completion or drop.
    kit: &'a I,
    /// Finished report being encoded incrementally.
    report: &'a RunReport,
    /// Current streaming phase.
    phase: ReportPhaseSchema,
    /// Active measurement start token closed on completion or drop.
    start: Option<I::Start>,
}

impl<C, I: Instruments> Drop for ReportStreamSchema<'_, C, I> {
    fn drop(&mut self) {
        if let Some(start) = self.start.take() {
            self.kit.leave(start, &[]);
        }
    }
}

impl<C: CellDisplayServicePort, I: Instruments> Iterator for ReportStreamSchema<'_, C, I> {
    type Item = IoResult<String>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            match self.phase {
                ReportPhaseSchema::Start(document) => {
                    self.start = Some(self.kit.enter(RenderPoint::Rows.into()));
                    self.phase = match document {
                        Document::Whole => ReportPhaseSchema::WholeJson,
                        Document::Lines => ReportPhaseSchema::Header,
                    };
                }
                ReportPhaseSchema::WholeJson => {
                    self.phase = ReportPhaseSchema::Done;
                    return Some(ReportSchema::from((self.report, self.cells)).encode_json());
                }
                ReportPhaseSchema::Header => {
                    self.phase = ReportPhaseSchema::Row(0_usize);
                    let mut line = String::new();
                    for (place, heading) in self.report.columns.iter().enumerate() {
                        if place > 0_usize {
                            line.push_str(TAB_STR);
                        }
                        line.push_str(heading.as_ref());
                    }
                    return Some(Ok(line));
                }
                ReportPhaseSchema::Row(index) => {
                    let Some(row) = self.report.rows.get(index) else {
                        self.phase = ReportPhaseSchema::Summary;
                        continue;
                    };
                    self.phase = ReportPhaseSchema::Row(index.saturating_add(1_usize));
                    let mut line = String::new();
                    for (place, slot) in row.cells.iter().enumerate() {
                        line.push_str(if place == 0_usize {
                            NEWLINE_STR
                        } else {
                            TAB_STR
                        });
                        if let Err(error) = write!(line, "{}", CellSchema::from((slot, self.cells)))
                        {
                            return Some(Err(IoError::other(error.to_string())));
                        }
                    }
                    return Some(Ok(line));
                }
                ReportPhaseSchema::Summary => {
                    self.phase = ReportPhaseSchema::Unread(0_usize);
                    if usize::from(self.report.shown) < usize::from(self.report.total) {
                        let line = format!(
                            "{NEWLINE_STR}{}{ROWS_WORD_STR}{}{MORE_STR}",
                            grouped(self.report.total),
                            grouped(self.report.shown),
                        );
                        return Some(Ok(line));
                    }
                }
                ReportPhaseSchema::Unread(index) => {
                    let Some(file) = self.report.unread.get(index) else {
                        self.phase = ReportPhaseSchema::TrailingNewline;
                        continue;
                    };
                    self.phase = ReportPhaseSchema::Unread(index.saturating_add(1_usize));
                    let line = [UNREAD_LINE_STR, &unread_line(file)].concat();
                    return Some(Ok(line));
                }
                ReportPhaseSchema::TrailingNewline => {
                    self.phase = ReportPhaseSchema::Done;
                    return Some(Ok(NEWLINE_STR.to_owned()));
                }
                ReportPhaseSchema::Done => {
                    if let Some(start) = self.start.take() {
                        self.kit.leave(start, &[]);
                    }
                    return None;
                }
            }
        }
    }
}

impl<C: CellDisplayServicePort, I: Instruments> ReportWriterServicePort for RowWriter<C, I> {
    fn stream_report<'a>(
        &'a self,
        report: &'a RunReport,
    ) -> impl Iterator<Item = IoResult<String>> + 'a {
        ReportStreamSchema {
            cells: &self.cells,
            kit: &self.kit,
            report,
            phase: ReportPhaseSchema::Start(self.document),
            start: None,
        }
    }
}

/// Writes the key of a JSON member and its trailing `:`.
fn write_key(out: &mut Vec<u8>, name: JsonKeySchema) -> IoResult<()> {
    serde_json::to_writer(&mut *out, &name)?;
    out.write_all(KEY_END)
}

/// Formats `number` with comma thousands separators.
fn grouped(number: RowCount) -> String {
    let digits = usize::from(number).to_string();
    let mut text = String::with_capacity(digits.len().saturating_add(digits.len() / 3_usize));
    for (place, digit) in digits.chars().enumerate() {
        if place > 0_usize && (digits.len().saturating_sub(place)).is_multiple_of(3_usize) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// Formats an unread file entry as `<path>: <reason>`.
fn unread_line(file: &Unread) -> String {
    [file.path.as_ref(), COLON, file.reason.as_ref()].concat()
}

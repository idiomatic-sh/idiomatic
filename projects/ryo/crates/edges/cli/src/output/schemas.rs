// the `--json` document of rows is written one row at a time: its frame is the fixed bytes below, and each value inside it is written by `serde_json`
//! The shape of the data this output does not control: each wire shape is a `<Name>Schema`, its
//! conversion into or from the workflow's types is explicit, and each refusal is a
//! `<Name>SchemaError`.
use super::RowWriter;
use crate::output::render::interface::{CellDisplay, ReportWriter};
use crate::output::render::types::{Document, RenderPoint};
use instrumentation::Instruments;
use ryo_query::{Cell, NodeFile, RunReport, Slot, Unread};
use ryo_relations::cells::types::Locatedness;
use ryo_relations::row_writer::types::ReportText;
use ryo_table::table::types::RowCount;
use serde::ser::SerializeStruct as _;
use serde::{Serialize, Serializer};
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::io::{Result as IoResult, Write};

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Between the cells of a line of text.
const TAB: &[u8] = b"\t";
/// Before each line of text after the headings.
const NEWLINE: &[u8] = b"\n";
/// Before the name of a file nothing read, in text.
const UNREAD_LINE: &[u8] = b"\nunread ";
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
const ROWS_WORD: &[u8] = b" rows; showing ";
/// Ends the line that says how many rows were shown.
const MORE: &[u8] = b". Use --limit <n> for more.";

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
struct CellSchema<'a, C> {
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

impl<C: CellDisplay> Display for CellSchema<'_, C> {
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

impl<C: CellDisplay> Serialize for CellSchema<'_, C> {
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

impl<C: CellDisplay, I: Instruments> ReportWriter for RowWriter<C, I> {
    fn document(&self) -> Document {
        self.document
    }

    fn write_report(&self, report: &RunReport, mut stream: impl Write) -> IoResult<()> {
        self.kit.measure(RenderPoint::Rows.into(), || {
            match self.document {
                Document::Whole => self.write_json(report, &mut stream),
                Document::Lines => self.write_text(report, &mut stream),
            }?;
            stream.flush()
        })
    }
}

impl<C: CellDisplay, I> RowWriter<C, I> {
    /// Writes `report` as one compact JSON document.
    fn write_json(&self, report: &RunReport, mut out: impl Write) -> IoResult<()> {
        let names: Vec<&str> = report.columns.iter().map(AsRef::as_ref).collect();
        let unread_lines: Vec<String> = report.unread.iter().map(unread_line).collect();
        out.write_all(OBJECT_OPEN)?;
        write_key(&mut out, JsonKeySchema::Columns)?;
        serde_json::to_writer(&mut out, &names)?;
        out.write_all(COMMA)?;
        write_key(&mut out, JsonKeySchema::Rows)?;
        out.write_all(ROW_OPEN)?;
        for (row_index, row) in report.rows.iter().enumerate() {
            if row_index > 0_usize {
                out.write_all(COMMA)?;
            }
            out.write_all(ROW_OPEN)?;
            for (cell_index, slot) in row.cells.iter().enumerate() {
                if cell_index > 0_usize {
                    out.write_all(COMMA)?;
                }
                serde_json::to_writer(&mut out, &CellSchema::from((slot, &self.cells)))?;
            }
            out.write_all(CLOSE)?;
        }
        out.write_all(CLOSE)?;
        out.write_all(COMMA)?;
        write_key(&mut out, JsonKeySchema::Count)?;
        out.write_all(usize::from(report.total).to_string().as_bytes())?;
        out.write_all(COMMA)?;
        write_key(&mut out, JsonKeySchema::Shown)?;
        out.write_all(usize::from(report.shown).to_string().as_bytes())?;
        out.write_all(COMMA)?;
        write_key(&mut out, JsonKeySchema::Unread)?;
        serde_json::to_writer(&mut out, &unread_lines)?;
        out.write_all(DOCUMENT_CLOSE)
    }

    /// Writes `report` as tab-separated text lines, optional truncation summary, and unread lines.
    fn write_text(&self, report: &RunReport, mut out: impl Write) -> IoResult<()> {
        for (place, heading) in report.columns.iter().enumerate() {
            if place > 0_usize {
                out.write_all(TAB)?;
            }
            out.write_all(heading.as_ref().as_bytes())?;
        }
        for row in &report.rows {
            for (place, slot) in row.cells.iter().enumerate() {
                out.write_all(if place == 0_usize { NEWLINE } else { TAB })?;
                write!(out, "{}", CellSchema::from((slot, &self.cells)))?;
            }
        }
        if usize::from(report.shown) < usize::from(report.total) {
            out.write_all(NEWLINE)?;
            out.write_all(grouped(report.total).as_bytes())?;
            out.write_all(ROWS_WORD)?;
            out.write_all(grouped(report.shown).as_bytes())?;
            out.write_all(MORE)?;
        }
        for file in &report.unread {
            out.write_all(UNREAD_LINE)?;
            out.write_all(unread_line(file).as_bytes())?;
        }
        out.write_all(NEWLINE)
    }
}

/// Writes the key of a JSON member and its trailing `:`.
fn write_key<W>(out: &mut W, name: JsonKeySchema) -> IoResult<()>
where
    W: Write,
{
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

// the `--json` document of rows is written one row at a time: its frame is the fixed bytes below, and each value inside it is written by `serde_json`
//! The shape of the data this output does not control: each wire shape is a `<Name>Schema`, its
//! conversion into or from the workflow's types is explicit, and each refusal is a
//! `<Name>SchemaError`.

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

use ryo_query::{Cell, NodeFile, RunReport, Slot, Unread};
use ryo_relations::{Cells as _, CellsService, Locatedness, UNLOCATED};
use ryo_table::RowCount;

use crate::output::render::types::Document;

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

/// Why writing rows to the output stream failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum RowsSchemaError {
    /// Whoever reads the answer stopped reading (`BrokenPipe`).
    #[error("whoever reads the answer stopped reading")]
    Closed,
    /// The stream refused the bytes with an I/O failure.
    #[error("{reason}")]
    Failed {
        /// Original I/O failure text.
        reason: String,
    },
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
pub(super) struct CellSchema<'a>(pub(super) &'a Slot);

impl<'a> From<&'a Slot> for CellSchema<'a> {
    fn from(slot: &'a Slot) -> Self {
        Self(slot)
    }
}

impl std::fmt::Display for CellSchema<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            Slot::Value(Cell::File(path)) => f.write_str(path.as_ref()),
            Slot::Value(Cell::Symbol(text)) => f.write_str(text.as_ref()),
            Slot::Value(Cell::Number(number)) => write!(f, "{}", number.0),
            Slot::Value(Cell::Flag(flag)) => write!(f, "{flag}"),
            Slot::Value(Cell::Node(node)) => match &node.file {
                NodeFile::Known(path) => {
                    f.write_str(path.as_ref())?;
                    f.write_str(NODE_SEPARATOR)?;
                    write!(f, "{}", u32::from(CellsService.node_position(node.id)))
                }
                NodeFile::Unknown => write!(f, "{}", u64::from(node.id)),
            },
            Slot::Value(Cell::Span(span))
                if CellsService.location(*span) == Locatedness::Absent =>
            {
                f.write_str(UNLOCATED.into())
            }
            Slot::Value(Cell::Span(span)) => {
                write!(f, "{}..{}", u32::from(span.start), u32::from(span.end))
            }
            Slot::Nothing => Ok(()),
        }
    }
}

impl serde::Serialize for CellSchema<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct as _;
        match self.0 {
            Slot::Value(Cell::File(path)) => serializer.serialize_str(path.as_ref()),
            Slot::Value(Cell::Symbol(text)) => serializer.serialize_str(text.as_ref()),
            Slot::Value(Cell::Number(number)) => serializer.serialize_i64(number.0),
            Slot::Value(Cell::Flag(flag)) => serializer.serialize_str(&flag.to_string()),
            Slot::Value(Cell::Node(_)) => serializer.serialize_str(&Self(self.0).to_string()),
            Slot::Value(Cell::Span(span))
                if CellsService.location(*span) == Locatedness::Located =>
            {
                let mut ends = serializer.serialize_struct("Span", 2_usize)?;
                ends.serialize_field("start", &u32::from(span.start))?;
                ends.serialize_field("end", &u32::from(span.end))?;
                ends.end()
            }
            Slot::Value(Cell::Span(_)) | Slot::Nothing => serializer.serialize_none(),
        }
    }
}

/// Writes a finished [`RunReport`] to a stream in either JSON (`Document::Whole`) or tabular text
/// (`Document::Lines`) form.
pub(super) struct RowsSchema<W> {
    /// Output stream receiving formatted bytes.
    out: W,
    /// Whether to write one JSON document or tab-separated text lines.
    document: Document,
}

impl<W> std::fmt::Debug for RowsSchema<W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct(stringify!(RowsSchema))
            .field("document", &self.document)
            .finish_non_exhaustive()
    }
}

impl<W> RowsSchema<W>
where
    W: std::io::Write,
{
    /// Builds a writer targeting `out` with `document` framing.
    #[must_use = "call write_report on the constructed RowsSchema"]
    pub(super) const fn new(out: W, document: Document) -> Self {
        Self { out, document }
    }

    /// Writes `report` completely to the underlying stream and flushes it.
    ///
    /// # Errors
    ///
    /// Returns [`RowsSchemaError::Closed`] on `BrokenPipe` or [`RowsSchemaError::Failed`] on any
    /// other write or flush failure.
    pub(super) fn write_report(&mut self, report: &RunReport) -> Result<(), RowsSchemaError> {
        let written = match self.document {
            Document::Whole => self.write_json(report),
            Document::Lines => self.write_text(report),
        };
        written
            .and_then(|()| self.out.flush())
            .map_err(|error| map_io_error(&error))
    }

    /// Writes `report` as one compact JSON document.
    fn write_json(&mut self, report: &RunReport) -> std::io::Result<()> {
        let names: Vec<&str> = report.columns.iter().map(AsRef::as_ref).collect();
        let unread_lines: Vec<String> = report.unread.iter().map(unread_line).collect();
        self.out.write_all(OBJECT_OPEN)?;
        write_key(&mut self.out, JsonKeySchema::Columns)?;
        serde_json::to_writer(&mut self.out, &names)?;
        self.out.write_all(COMMA)?;
        write_key(&mut self.out, JsonKeySchema::Rows)?;
        self.out.write_all(ROW_OPEN)?;
        for (row_index, row) in report.rows.iter().enumerate() {
            if row_index > 0_usize {
                self.out.write_all(COMMA)?;
            }
            self.out.write_all(ROW_OPEN)?;
            for (cell_index, slot) in row.cells.iter().enumerate() {
                if cell_index > 0_usize {
                    self.out.write_all(COMMA)?;
                }
                serde_json::to_writer(&mut self.out, &CellSchema::from(slot))?;
            }
            self.out.write_all(CLOSE)?;
        }
        self.out.write_all(CLOSE)?;
        self.out.write_all(COMMA)?;
        write_key(&mut self.out, JsonKeySchema::Count)?;
        self.out
            .write_all(usize::from(report.total).to_string().as_bytes())?;
        self.out.write_all(COMMA)?;
        write_key(&mut self.out, JsonKeySchema::Shown)?;
        self.out
            .write_all(usize::from(report.shown).to_string().as_bytes())?;
        self.out.write_all(COMMA)?;
        write_key(&mut self.out, JsonKeySchema::Unread)?;
        serde_json::to_writer(&mut self.out, &unread_lines)?;
        self.out.write_all(DOCUMENT_CLOSE)
    }

    /// Writes `report` as tab-separated text lines, optional truncation summary, and unread lines.
    fn write_text(&mut self, report: &RunReport) -> std::io::Result<()> {
        for (place, heading) in report.columns.iter().enumerate() {
            if place > 0_usize {
                self.out.write_all(TAB)?;
            }
            self.out.write_all(heading.as_ref().as_bytes())?;
        }
        for row in &report.rows {
            for (place, slot) in row.cells.iter().enumerate() {
                self.out
                    .write_all(if place == 0_usize { NEWLINE } else { TAB })?;
                write!(self.out, "{}", CellSchema(slot))?;
            }
        }
        if usize::from(report.shown) < usize::from(report.total) {
            self.out.write_all(NEWLINE)?;
            self.out.write_all(grouped(report.total).as_bytes())?;
            self.out.write_all(ROWS_WORD)?;
            self.out.write_all(grouped(report.shown).as_bytes())?;
            self.out.write_all(MORE)?;
        }
        for file in &report.unread {
            self.out.write_all(UNREAD_LINE)?;
            self.out.write_all(unread_line(file).as_bytes())?;
        }
        self.out.write_all(NEWLINE)
    }
}

/// Writes `report` to `out` in `document` framing and flushes it.
///
/// # Errors
///
/// Returns [`RowsSchemaError::Closed`] on `BrokenPipe` or [`RowsSchemaError::Failed`] on any
/// other write or flush failure.
pub(super) fn write_rows<W>(
    out: W,
    document: Document,
    report: &RunReport,
) -> Result<(), RowsSchemaError>
where
    W: std::io::Write,
{
    RowsSchema::new(out, document).write_report(report)
}

/// Maps an I/O write/flush error to [`RowsSchemaError`].
fn map_io_error(error: &std::io::Error) -> RowsSchemaError {
    if error.kind() == std::io::ErrorKind::BrokenPipe {
        RowsSchemaError::Closed
    } else {
        RowsSchemaError::Failed {
            reason: error.to_string(),
        }
    }
}

/// Writes the key of a JSON member and its trailing `:`.
fn write_key<W>(out: &mut W, name: JsonKeySchema) -> std::io::Result<()>
where
    W: std::io::Write,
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

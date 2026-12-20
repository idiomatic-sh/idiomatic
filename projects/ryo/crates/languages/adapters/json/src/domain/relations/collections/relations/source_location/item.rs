//! The `source_location` relation of the language: where every element of a walked file is, by
//! its lines, its columns and its bytes.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::JsonFile;
use ryo_language::FileSummary;
use ryo_language::Integer;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::RelationsItem;
use ryo_language::SignedCellCount;
use ryo_language::SourceLocation;
use ryo_language::TableOrdinal;
use ryo_language::author::types::ByteSlice;

/// Fills the `source_location` rows of one JSON file from its finished tree.
pub(super) struct SourceLocationItem<I, V> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Syntax operations.
    view: V,
}

impl<I, V> SourceLocationItem<I, V> {
    /// Bind the collaborators selected by the provider.
    pub(super) const fn new(instruments: I, view: V) -> Self {
        Self { instruments, view }
    }
}

/// One-based line and zero-based byte column for a single offset in a file.
#[derive(Clone, Copy, Debug)]
struct LinePlace {
    /// One-based line number.
    line: Integer,
    /// Zero-based byte offset from the start of `line`.
    column: Integer,
}

/// Populates `starts` with the byte offset where each line begins, reusing heap capacity.
fn fill_line_starts(text: ByteSlice<'_>, starts: &mut Vec<Offset>) {
    let raw: &[u8] = text.into();
    starts.clear();
    starts.push(Offset::from(0_u32));
    for (at, &byte) in raw.iter().enumerate() {
        let next = at + 1;
        let newline = byte == b'\n' || (byte == b'\r' && raw.get(next) != Some(&b'\n'));
        if newline {
            starts.push(Offset::from(TableOrdinal::from_index(next).0));
        }
    }
}

/// The line, from one, and the column, in bytes from the start of the line, of an offset.
fn place(starts: &[Offset], offset: Offset) -> LinePlace {
    let line = starts.partition_point(|start| *start <= offset).max(1);
    let start = starts
        .get(line.saturating_sub(1))
        .copied()
        .unwrap_or_else(|| Offset::from(0_u32));
    LinePlace {
        line: Integer::from(SignedCellCount::from_index(line).0),
        column: Integer::from(i64::from(
            u32::from(offset).saturating_sub(u32::from(start)),
        )),
    }
}

ryo_language::fills! {
    SourceLocationItem<I, V: FileViewServicePort<Instruments = I>> => SourceLocation,
    file<'f>(JsonFile<'f>) |file, _words, rows, _kit, owner| {
        /// One row of the relation.
        type Row = <SourceLocation as RelationsItem>::Row;
        let syntax = file.syntax;
        if file.model.line_starts.is_empty() {
            fill_line_starts(syntax.text, &mut file.model.line_starts);
        }
        let starts = &file.model.line_starts;
        let count = TableOrdinal::from_index(FileSummary::from(syntax.table).elements).0;
        for raw in 0..count {
            let id = Position::from(raw);
            let span = owner.view.span_at(&syntax, id);
            let begin = place(starts, span.start);
            let finish = place(starts, span.end);
            rows.write(Row {
                id: owner.view.node_cell(&syntax, id),
                file: syntax.file,
                span,
                start_line: begin.line,
                end_line: finish.line,
                start_byte: Integer::from(i64::from(u32::from(span.start))),
                end_byte: Integer::from(i64::from(u32::from(span.end))),
                start_column: begin.column,
                end_column: finish.column,
            });
        }
    }
}

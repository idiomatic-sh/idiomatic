//! The `source_location` relation of the language: where every element of a walked file is, by its lines, its columns and its bytes.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::CssFile;
use ryo_language::FileSummary;
use ryo_language::Integer;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::SignedCellCount;
use ryo_language::SourceLocation;
use ryo_language::SourceLocationRow;
use ryo_language::TableOrdinal;
use ryo_language::author::types::ByteSlice;

/// Fills the `source_location` rows of one CSS file from its file tree using a reused line-starts buffer.
pub(super) struct SourceLocationItem<I, R> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Reader selected when the worker was built.
    view: R,
}

impl<I, R> SourceLocationItem<I, R> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, view: R) -> Self {
        Self { instruments, view }
    }
}

/// One-based line and zero-based byte column of a source offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LineColumn {
    /// One-based line number.
    line: Integer,
    /// Zero-based byte column within `line`.
    column: Integer,
}

/// Populates `starts` with the byte offset of each line start: zero first, then after each `\n` or lone `\r`.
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

/// Returns the one-based line and zero-based byte column of `offset` using `starts`.
fn place(starts: &[Offset], offset: Offset) -> LineColumn {
    let line = starts.partition_point(|start| *start <= offset).max(1);
    let start = starts.get(line - 1).copied().unwrap_or(Offset::from(0_u32));
    LineColumn {
        line: Integer::from(SignedCellCount::from_index(line).0),
        column: Integer::from(i64::from(
            u32::from(offset).saturating_sub(u32::from(start)),
        )),
    }
}

ryo_language::fills! {
    SourceLocationItem<I, R: FileViewServicePort<Instruments = I>> => SourceLocation,
    file<'f>(CssFile<'f>) |file, _words, rows, _kit, owner| {
        let syntax = file.syntax;
        fill_line_starts(syntax.text, file.line_starts);
        let starts = file.line_starts.as_slice();
        let elements = FileSummary::from(syntax.table).elements;
        let count = TableOrdinal::from_index(usize::from(elements)).0;
        for id in (0_u32..count).map(Position::from) {
            let span = owner.view.span_at(&syntax, id);
            let start = place(starts, span.start);
            let end = place(starts, span.end);
            rows.write(SourceLocationRow {
                id: owner.view.node_cell(&syntax, id),
                file: syntax.file,
                span,
                start_line: start.line,
                end_line: end.line,
                start_byte: Integer::from(i64::from(u32::from(span.start))),
                end_byte: Integer::from(i64::from(u32::from(span.end))),
                start_column: start.column,
                end_column: end.column,
            });
        }
    }
}

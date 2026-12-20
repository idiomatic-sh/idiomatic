//! The `source_location` relation of the language: where every element of a walked file is, by its lines, its columns and its bytes.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::MarkdownFile;
use ryo_language::FileSummary;
use ryo_language::Integer;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::SignedCellCount;
use ryo_language::SourceLocation;
use ryo_language::SourceLocationRow;
use ryo_language::TableOrdinal;
use ryo_language::author::types::ByteSlice;

/// Fills the `source_location` rows of one Markdown file from its file tree.
pub(super) struct SourceLocationItem<I, V> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Worker-bound view operations.
    view: V,
}

impl<I, V> SourceLocationItem<I, V> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, view: V) -> Self {
        Self { instruments, view }
    }
}

/// One-based line and zero-based byte column resolved from line-start offsets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LineColumn {
    /// One-based line number.
    line: Integer,
    /// Byte column from the start of the line.
    column: Integer,
}

/// Populates `starts` with where each line of `text` begins: the first at zero, every other after
/// a line feed or a lone carriage return, reusing `starts`'s allocation across files.
fn fill_line_starts(text: ByteSlice<'_>, starts: &mut Vec<Offset>) {
    let bytes: &[u8] = text.into();
    starts.clear();
    starts.push(Offset::from(0_u32));
    starts.extend(bytes.iter().enumerate().filter_map(|(at, &byte)| {
        let next = at + 1;
        let newline = byte == b'\n' || (byte == b'\r' && bytes.get(next) != Some(&b'\n'));
        newline.then(|| Offset::from(TableOrdinal::from_index(next).0))
    }));
}

/// The line, from one, and the column, in bytes from the start of the line, of an offset of the file.
fn place(starts: &[Offset], offset: Offset) -> LineColumn {
    let line = starts.partition_point(|start| *start <= offset).max(1);
    let start = starts
        .get(line - 1)
        .copied()
        .unwrap_or_else(|| Offset::from(0_u32));
    LineColumn {
        line: Integer::from(SignedCellCount::from_index(line).0),
        column: Integer::from(i64::from(
            u32::from(offset).saturating_sub(u32::from(start)),
        )),
    }
}

ryo_language::fills! {
    SourceLocationItem<I, V: FileViewServicePort<Instruments = I>> => SourceLocation,
    file<'f>(MarkdownFile<'f>) |file, _words, rows, _kit, owner| {
            let syntax = file.syntax;
            fill_line_starts(syntax.text, file.line_starts);
            let count = TableOrdinal::from_index(FileSummary::from(syntax.table).elements).0;
            for id in (0..count).map(Position::from) {
                let span = owner.view.span_at(&syntax, id);
                let start = place(file.line_starts, span.start);
                let end = place(file.line_starts, span.end);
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

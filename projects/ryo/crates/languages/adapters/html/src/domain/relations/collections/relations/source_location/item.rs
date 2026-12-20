//! The `source_location` relation of the language: where every element of a walked file is, by its lines, its columns and its bytes.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::HtmlFile;
use ryo_language::Integer;
use ryo_language::Offset;
use ryo_language::SignedCellCount;
use ryo_language::SourceLocation;
use ryo_language::SourceLocationRow;
use ryo_language::TableOrdinal;
use ryo_language::author::types::ByteSlice;

/// Fills the `source_location` rows of one HTML file from its file tree.
pub(super) struct SourceLocationItem<I, V> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Read the walked file through the selected service.
    view: V,
}

impl<I, V> SourceLocationItem<I, V> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, view: V) -> Self {
        Self { instruments, view }
    }
}

/// One-based line number and zero-based byte column within that line.
#[derive(Clone, Copy, Debug)]
struct SourcePoint {
    /// One-based line index.
    line: Integer,
    /// Zero-based byte offset from the start of `line`.
    column: Integer,
}

/// Populates `starts` with the byte offset where each line of `source` begins: zero first, then after every `\n` or lone `\r`.
fn fill_line_starts(source: ByteSlice<'_>, starts: &mut Vec<Offset>) {
    let text = <&[u8]>::from(source);
    starts.clear();
    starts.push(Offset::from(0_u32));
    for (at, &byte) in text.iter().enumerate() {
        let next = at + 1_usize;
        let newline = byte == b'\n' || (byte == b'\r' && text.get(next) != Some(&b'\n'));
        if newline {
            starts.push(Offset::from(TableOrdinal::from_index(next).0));
        }
    }
}

/// The line, from one, and the column, in bytes from the start of the line, of an offset of the file.
fn place(starts: &[Offset], offset: Offset) -> SourcePoint {
    let line = starts
        .partition_point(|start| *start <= offset)
        .max(1_usize);
    let start = starts
        .get(line - 1_usize)
        .copied()
        .unwrap_or_else(|| Offset::from(0_u32));
    SourcePoint {
        line: Integer::from(SignedCellCount::from_index(line).0),
        column: Integer::from(i64::from(
            u32::from(offset).saturating_sub(u32::from(start)),
        )),
    }
}

ryo_language::fills! {
    SourceLocationItem<I, V: FileViewServicePort<I>> => SourceLocation,
    file<'f>(HtmlFile<'f>) |file, _words, rows, _kit, owner| {
        let tree = file.tree;
        let bytes = <&[u8]>::from(file.source);
        let starts = &mut *file.line_starts;
        fill_line_starts(file.source, starts);
        for id in owner.view.elements(tree) {
            let span = owner.view.span_at(tree, id);
            let start_raw = u32::from(span.start);
            let end_raw = u32::from(span.end);
            if start_raw > end_raw || usize::try_from(end_raw).unwrap_or(usize::MAX) > bytes.len() {
                continue;
            }
            let start_point = place(starts, span.start);
            let end_point = place(starts, span.end);
            rows.write(SourceLocationRow {
                id: owner.view.node_cell(file.file, id),
                file: file.file,
                span,
                start_line: start_point.line,
                end_line: end_point.line,
                start_byte: Integer::from(i64::from(start_raw)),
                end_byte: Integer::from(i64::from(end_raw)),
                start_column: start_point.column,
                end_column: end_point.column,
            });
        }

    }
}

//! The `source_location` relation of the language: where every element of a walked file is, by its lines, its columns and its bytes.

use crate::domain::file_view::types::GoWalk;
use crate::domain::syntax::service::{node_cell, span_of};
use ryo_language::{
    ByteSlice, Integer, Offset, Position, SourceLocation, SourceLocationRow, TreeRead as _,
};

/// Fills the `source_location` rows of one Go file from its tree.
pub(crate) struct SourceLocationItem;

/// A 1-based line and 0-based byte column within a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LineColumn {
    /// 1-based line number.
    line: Integer,
    /// 0-based byte offset from the start of the line.
    column: Integer,
}

/// Fills `starts` with where each line of the file starts: the first at zero, every other after a line feed or a lone carriage return.
fn fill_line_starts(text: ByteSlice<'_>, starts: &mut Vec<Offset>) {
    let raw: &[u8] = text.into();
    starts.clear();
    starts.push(Offset::from(0_u32));
    for (at, &byte) in raw.iter().enumerate() {
        let next = at + 1;
        let newline = byte == b'\n' || (byte == b'\r' && raw.get(next) != Some(&b'\n'));
        if newline {
            starts.push(Offset::from(u32::try_from(next).unwrap_or(u32::MAX)));
        }
    }
}

/// The line, from one, and the column, in bytes from the start of the line, of an offset of the file.
fn place(starts: &[Offset], offset: Offset) -> LineColumn {
    let line = starts.partition_point(|start| *start <= offset).max(1);
    let start = starts.get(line - 1).copied().unwrap_or(Offset::from(0_u32));
    LineColumn {
        line: Integer::from(i64::try_from(line).unwrap_or(i64::MAX)),
        column: Integer::from(i64::from(
            u32::from(offset).saturating_sub(u32::from(start)),
        )),
    }
}

ryo_language::fills! {
    SourceLocationItem => SourceLocation, walk(GoWalk) |file, _words, rows| {
        let tree = file.tree;
        fill_line_starts(tree.source, &mut file.scratch.line_starts);
        let starts = &file.scratch.line_starts;
        let count = u32::try_from(usize::from(tree.table.element_count())).unwrap_or(u32::MAX);
        for id in (0..count).map(Position::from) {
            let span = span_of(&tree, id);
            let start_place = place(starts, span.start);
            let end_place = place(starts, span.end);
            rows.write(SourceLocationRow {
                id: node_cell(&tree, id),
                file: tree.file,
                span,
                start_line: start_place.line,
                end_line: end_place.line,
                start_byte: Integer::from(i64::from(u32::from(span.start))),
                end_byte: Integer::from(i64::from(u32::from(span.end))),
                start_column: start_place.column,
                end_column: end_place.column,
            });
        }
    }
}

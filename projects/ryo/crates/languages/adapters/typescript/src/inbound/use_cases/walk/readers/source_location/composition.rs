//! The filler of `source-location`: where every element of a walked file is, by its lines, its columns and its bytes.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::model::interface::Model as _;
use crate::domain::model::service::ModelService;
use ryo_language::{ByteSlice, Integer, Offset, Position, TreeRead as _};

/// Fills the `source-location` rows of one TypeScript file from its file tree.
pub(crate) struct SourceLocationItem;

/// One-based line and zero-based byte column for a source offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LineColumn {
    /// One-based line number.
    line: Integer,
    /// Zero-based byte column within `line`.
    column: Integer,
}

/// Populates `starts` with the byte offsets at which lines of `source` begin, reusing its allocation.
fn fill_line_starts(source: ByteSlice<'_>, starts: &mut Vec<Offset>) {
    let bytes = <&[u8]>::from(source);
    starts.clear();
    starts.push(Offset::from(0_u32));
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        let newline = matches!(*byte, b'\r' | b'\n');
        if *byte == b'\r' && bytes.get(at + 1) == Some(&b'\n') {
            at += 1;
        }
        at += 1;
        if newline {
            starts.push(Offset::from(u32::try_from(at).unwrap_or(u32::MAX)));
        }
    }
}

/// The one-based line and the zero-based byte column of `offset`.
fn place(starts: &[Offset], offset: Offset) -> LineColumn {
    let offset_bytes = u32::from(offset);
    let line = starts
        .partition_point(|start| u32::from(*start) <= offset_bytes)
        .max(1);
    let start = starts.get(line - 1).copied().map_or(0_u32, u32::from);
    LineColumn {
        line: Integer::from(i64::try_from(line).unwrap_or(i64::MAX)),
        column: Integer::from(i64::from(offset_bytes.saturating_sub(start))),
    }
}

ryo_language::fills! {
    SourceLocationItem => ryo_language::SourceLocation, walk(TypeScriptWalk) |file, _words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::SourceLocation as ryo_language::RelationsItem>::Row;
        let bytes = <&[u8]>::from(file.source);
        let mut starts = file.model.lines.borrow_mut();
        fill_line_starts(file.source, &mut starts);
        let count = u32::try_from(usize::from(file.table.element_count())).unwrap_or(u32::MAX);
        for id in (0..count).map(Position::from) {
            let span = FileViewService.span_at(file, id);
            let start_u32 = u32::from(span.start);
            let end_u32 = u32::from(span.end);
            if start_u32 > end_u32 || usize::try_from(end_u32).unwrap_or(usize::MAX) > bytes.len() {
                continue;
            }
            let start_pos = place(&starts, span.start);
            let end_pos = place(&starts, span.end);
            rows.write(Row {
                id: FileViewService.node_cell(file, id),
                file: file.file,
                span,
                start_line: start_pos.line,
                end_line: end_pos.line,
                start_byte: Integer::from(i64::from(start_u32)),
                end_byte: Integer::from(i64::from(end_u32)),
                start_column: start_pos.column,
                end_column: end_pos.column,
            });
        }
        if let Some(patterns) = file.patterns {
            for element in &patterns.elements {
                let span = element.span;
                let start_u32 = u32::from(span.start);
                let end_u32 = u32::from(span.end);
                if start_u32 > end_u32
                    || usize::try_from(end_u32).unwrap_or(usize::MAX) > bytes.len()
                {
                    continue;
                }
                let start_pos = place(&starts, span.start);
                let end_pos = place(&starts, span.end);
                rows.write(Row {
                    id: FileViewService.node_cell(file, element.id),
                    file: file.file,
                    span,
                    start_line: start_pos.line,
                    end_line: end_pos.line,
                    start_byte: Integer::from(i64::from(start_u32)),
                    end_byte: Integer::from(i64::from(end_u32)),
                    start_column: start_pos.column,
                    end_column: end_pos.column,
                });
            }
        }
        ModelService.release_lines(&mut starts);
    }
}

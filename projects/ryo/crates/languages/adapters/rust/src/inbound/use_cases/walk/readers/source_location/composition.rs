//! The filler of `source-location`: where every element of a walked file is, by its lines, its columns and its bytes. A line ends at
//! `\n`, at `\r` and at `\r\n`; a column is the bytes from the start of its line; a line is numbered from one.

use crate::domain::file_view::interface::{ReadFile, RustFill, RustFillRows};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::model::interface::{Model as _, ReadLines as _};
use crate::domain::model::service::ModelService;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Dictionary, ElementReads as _, ElementReadsService,
    Integer, Offset, RelationsItem, Rows, SourceLocation,
};

/// Fills the `source-location` rows of one Rust file from its elements.
pub(crate) struct SourceLocationItem;

/// One-based line and zero-based byte column for a single offset in a file.
#[derive(Clone, Copy, Debug)]
struct LineColumn {
    /// One-based line number.
    line: Integer,
    /// Zero-based byte offset from the start of `line`.
    column: Integer,
}

/// The line, from one, and the column of the offset.
fn place(starts: &[Offset], offset: Offset) -> LineColumn {
    let through = starts.partition_point(|start| *start <= offset);
    let start = through
        .checked_sub(1)
        .and_then(|line| starts.get(line))
        .copied()
        .unwrap_or_else(|| Offset::from(0_u32));
    LineColumn {
        line: Integer::from(i64::try_from(through).unwrap_or(i64::MAX)),
        column: Integer::from(i64::from(
            u32::from(offset).saturating_sub(u32::from(start)),
        )),
    }
}

impl RustFill for SourceLocationItem {
    type Relation = SourceLocation;
}

impl<I: ryo_language::Instruments, V: ReadFile> RustFillRows<SourceLocationItem>
    for FileViewService<I, V>
{
    ryo_language::fills! {
        method SourceLocationItem, kit => view;
        fn fill(
            file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
            _words: &mut Dictionary<impl ryo_language::Instruments>,
            rows: &mut impl Rows<<SourceLocation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <SourceLocation as RelationsItem>::Row;
            let FileParts {
                tree: owned, model, ..
            } = view.split(file);
            let tree = &owned;
            let source_bytes: &[u8] = tree.source.into();
            let starts = ModelService.lines(kit).line_starts(tree.source, model);
            for position in view.visited(tree.elements, VisitScope::WithExpansions) {
                let start = ElementReadsService.start_at(tree.elements, position);
                let end = ElementReadsService.end_at(tree.elements, position);
                let span = ByteSpan { start, end };
                if span.start > span.end
                    || usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX) > source_bytes.len()
                {
                    continue;
                }
                let begin = place(starts, span.start);
                let finish = place(starts, span.end);
                rows.write(Row {
                    id: CellsService.node_id(tree.file, position),
                    file: tree.file,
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
}

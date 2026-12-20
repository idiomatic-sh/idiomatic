//! The filler of `source-location`: where every element of a walked file is, by its lines, its columns and its bytes.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::model::interface::ModelServicePort;
use ryo_language::FileSummary;
use ryo_language::Integer;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::RelationsItem;
use ryo_language::SignedCellCount;
use ryo_language::SourceLocation;
use ryo_language::TableOrdinal;

/// Fills the `source-location` rows of one TypeScript file from its file tree.
pub(super) struct SourceLocationItem<I, V, M> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-owned index manager.
    model: M,
}

impl<I, V, M> SourceLocationItem<I, V, M> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, views: V, model: M) -> Self {
        Self {
            instruments,
            views,
            model,
        }
    }
}

/// One-based line and zero-based byte column for a source offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LineColumn {
    /// One-based line number.
    line: Integer,
    /// Zero-based byte column within `line`.
    column: Integer,
}

/// The one-based line and the zero-based byte column of `offset`.
fn place(starts: &[Offset], offset: Offset) -> LineColumn {
    let offset_bytes = u32::from(offset);
    let line = starts
        .partition_point(|start| u32::from(*start) <= offset_bytes)
        .max(1);
    let start = starts.get(line - 1).copied().map_or(0_u32, u32::from);
    LineColumn {
        line: Integer::from(SignedCellCount::from_index(line).0),
        column: Integer::from(i64::from(offset_bytes.saturating_sub(start))),
    }
}

ryo_language::fills! {
    SourceLocationItem<I, V: FileViewServicePort<Instruments = I>, M: ModelServicePort<Instruments = I>> => SourceLocation,
    file<'f>(TypeScriptFile<'f>) |file, _words, rows, _kit, owner| {
        /// One row of the relation.
        type Row = <SourceLocation as RelationsItem>::Row;
        let bytes = <&[u8]>::from(file.source);
        let mut starts = file.model.lines.borrow_mut();
        owner.model.line_starts(file.source, &mut starts);
        let count = TableOrdinal::from_index(FileSummary::from(file.table).elements).0;
        for id in (0..count).map(Position::from) {
            let span = owner.views.span_at(file, id);
            let start_u32 = u32::from(span.start);
            let end_u32 = u32::from(span.end);
            if start_u32 > end_u32 || usize::try_from(end_u32).unwrap_or(usize::MAX) > bytes.len() {
                continue;
            }
            let start_pos = place(&starts, span.start);
            let end_pos = place(&starts, span.end);
            rows.write(Row {
                id: owner.views.node_cell(file, id),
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
                    id: owner.views.node_cell(file, element.id),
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
        owner.model.release_lines(&mut starts);
    }
}

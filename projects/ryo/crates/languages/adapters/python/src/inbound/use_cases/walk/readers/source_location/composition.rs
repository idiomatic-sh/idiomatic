//! The filler of `source-location`: where every element of a walked file is, by its lines, its columns and its bytes. Today's
//! reading answers the relation with the engine's own reader of an element table; the walk's table has no such reader, so the
//! language fills it here, beside its walk.

use crate::domain::layout_facts::interface::LayoutFacts as _;
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::service::NodeService;
use crate::types::IndexedFile;

use ryo_language::{Integer, Position, TreeRead as _};

/// Fills the `source-location` rows of one Python file from its node table.
pub(crate) struct SourceLocationItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> SourceLocationItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

ryo_language::fills! {
    SourceLocationItem<I> => ryo_language::SourceLocation, file<'f>(IndexedFile<'f, I>) |file, _words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::SourceLocation as ryo_language::RelationsItem>::Row;
        let lines = &mut file.buffers.lines;
        file.layout.line_starts(&file.syntax, lines);
        let count = u32::try_from(usize::from((file.syntax.table).element_count())).unwrap_or(u32::MAX);
        // Elements come in tree order, so each starts at or after the line the last one did.
        let mut near = 1;
        for id in (0..count).map(Position::from) {
            let span = NodeService.span_at(&file.syntax, id);
            let start = file.layout.line_place_near(lines, span.start, ryo_language::Count::from(near));
            near = usize::try_from(i64::from(start.line)).unwrap_or(1);
            let end = file.layout.line_place_near(lines, span.end, ryo_language::Count::from(near));
            rows.write(Row {
                id: NodeService.node_cell(&file.syntax, id),
                file: file.syntax.file,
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

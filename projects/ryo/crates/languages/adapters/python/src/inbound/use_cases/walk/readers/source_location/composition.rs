//! The filler of `source-location`: where every element of a walked file is, by its lines, its columns and its bytes. Today's
//! reading answers the relation with the engine's own reader of an element table; the walk's table has no such reader, so the
//! language fills it here, beside its walk.

use crate::domain::layout_facts::interface::LayoutFacts as _;
use crate::domain::layout_facts::service::LayoutFactsService;
use crate::domain::model_view::types::PythonWalk;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;

use ryo_language::{Integer, Position, TreeRead as _};

/// Fills the `source-location` rows of one Python file from its node table.
pub(crate) struct SourceLocationItem;

ryo_language::fills! {
    SourceLocationItem => ryo_language::SourceLocation, walk(PythonWalk) |file, _words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::SourceLocation as ryo_language::RelationsItem>::Row;
        let lines = &mut file.buffers.lines;
        LayoutFactsService.line_starts(&file.syntax, lines);
        let count = u32::try_from(usize::from((file.syntax.table).element_count())).unwrap_or(u32::MAX);
        // Elements come in tree order, so each starts at or after the line the last one did.
        let mut near = 1;
        for id in (0..count).map(Position::from) {
            let span = NodeService.span_at(&file.syntax, id);
            let start = LayoutFactsService.line_place_near(lines, span.start, ryo_language::Count::from(near));
            near = usize::try_from(i64::from(start.line)).unwrap_or(1);
            let end = LayoutFactsService.line_place_near(lines, span.end, ryo_language::Count::from(near));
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
        const SOFT_CAP_LINE_STARTS: usize = 16_384;
        lines.0.clear();
        if lines.0.capacity() > SOFT_CAP_LINE_STARTS {
            lines.0.shrink_to(SOFT_CAP_LINE_STARTS);
        }
    }
}

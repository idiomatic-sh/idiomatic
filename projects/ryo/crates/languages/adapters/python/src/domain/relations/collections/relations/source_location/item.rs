//! Source coordinates for every element in the walked Python file.
use crate::domain::layout_facts::interface::LayoutFactsServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Count;
use ryo_language::FileSummary;
use ryo_language::Integer;
use ryo_language::Position;
use ryo_language::RelationsItem;
use ryo_language::SourceLocation;
use ryo_language::TableOrdinal;

/// Reads the `source-location` rows of one Python file from its syntax tree.
pub(super) struct SourceLocationItem<I, G, A> {
    /// Worker recorder.
    instruments: I,
    /// Worker node reader.
    nodes: G,
    /// Worker layout projection.
    layout: A,
}

impl<I, G, A> SourceLocationItem<I, G, A> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, nodes: G, layout: A) -> Self {
        Self {
            instruments,
            nodes,
            layout,
        }
    }
}

ryo_language::fills! {
    SourceLocationItem<I, G: NodeServicePort, A: LayoutFactsServicePort> => SourceLocation, file<'f>(PythonFile<'f>) |file, _words, rows, _kit, owner| {
            /// One row of the relation.
            type Row = <SourceLocation as RelationsItem>::Row;
            let lines = &mut file.buffers.lines;
            owner.layout.line_starts(&file.syntax, lines);
            let count = TableOrdinal::from_index(FileSummary::from(file.syntax.table).elements).0;
            // Elements come in tree order, so each starts at or after the line the last one did.
            let mut near = 1;
            for id in (0..count).map(Position::from) {
                let span = owner.nodes.span_at(&file.syntax, id);
                let start = owner.layout.line_place_near(lines, span.start, Count::from(near));
                if let Ok(line) = usize::try_from(i64::from(start.line)) { near = line; }
                let end = owner.layout.line_place_near(lines, span.end, Count::from(near));
                rows.write(Row {
                    id: owner.nodes.node_cell(&file.syntax, id),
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

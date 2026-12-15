//! Source coordinates for every element in the walked Python file.

use crate::domain::layout_facts::interface::LayoutFactsServicePort;
use crate::types::IndexedFile;
use ryo_language::{Integer, Position};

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

impl<
    I: ryo_language::Instruments,
    G: crate::domain::node::interface::NodeServicePort,
    A: LayoutFactsServicePort,
> ryo_language::FillItem for SourceLocationItem<I, G, A>
{
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::SourceLocation;
    ryo_language::fills! {
        method SourceLocationItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<ryo_language::SourceLocationRow>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::SourceLocation as ryo_language::RelationsItem>::Row;
            let lines = &mut file.buffers.lines;
            self.layout.line_starts(&file.syntax, lines);
            let count = u32::try_from(usize::from(ryo_language::FileSummary::from(file.syntax.table).elements)).unwrap_or(u32::MAX);
            // Elements come in tree order, so each starts at or after the line the last one did.
            let mut near = 1;
            for id in (0..count).map(Position::from) {
                let span = self.nodes.span_at(&file.syntax, id);
                let start = self.layout.line_place_near(lines, span.start, ryo_language::Count::from(near));
                near = usize::try_from(i64::from(start.line)).unwrap_or(1);
                let end = self.layout.line_place_near(lines, span.end, ryo_language::Count::from(near));
                rows.write(Row {
                    id: self.nodes.node_cell(&file.syntax, id),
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
}

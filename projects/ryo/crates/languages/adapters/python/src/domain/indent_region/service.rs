//! Fills Python's named `indent-region` relation into a column sink.

use super::interface::IndentRegion;
use crate::domain::indent_region::constants::INCOMPLETE;
use crate::domain::layout_facts::types::IndentationRegion;
use crate::domain::node_projection::types::SyntaxFile;

use ryo_language::{
    Cells, Dictionary, FileRows, Integer, SyntaxCompleteness, TableFill, ToolMessage, Value,
};

/// The named relation reader selected by a linked walk.
#[derive(Debug)]
pub(crate) struct IndentRegionService<I, L, N, C> {
    /// File-level indentation scan.
    layout: L,
    /// File row projections.
    nodes: N,
    /// Engine cell conversions.
    cells: C,
    /// Kit selected at provider construction.
    instruments: I,
}

impl<
    I: ryo_language::Instruments,
    L,
    N: crate::domain::node_projection::interface::NodeRows
        + crate::domain::node_projection::interface::NodeWords,
    C: Cells,
> IndentRegionService<I, L, N, C>
{
    /// Binds the measuring kit once at link time.
    #[must_use = "returns the named relation reader"]
    pub(crate) const fn new(layout: L, nodes: N, cells: C, instruments: I) -> Self {
        Self {
            layout,
            nodes,
            cells,
            instruments,
        }
    }
    /// Both direct file views and linked walks share the same complete and partial row policy.
    fn write_regions(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        regions: &[IndentationRegion],
        words: &mut Dictionary<impl ryo_language::Instruments>,
        sink: &mut (impl TableFill + ?Sized),
        completeness: SyntaxCompleteness,
    ) -> FileRows {
        if completeness == SyntaxCompleteness::Incomplete {
            return FileRows::Partial(ToolMessage::from(INCOMPLETE.to_owned()));
        }
        let mut id_col = sink.take();
        let mut parent_col = sink.take();
        let mut indent_col = sink.take();
        let mut start_col = sink.take();
        let mut end_col = sink.take();
        let mut file_col = sink.take();
        let mut span_col = sink.take();

        for region in regions {
            let indentation =
                self.nodes
                    .text_between(file, region.span.start, region.indentation_end);
            id_col.push(
                self.cells
                    .to_bits(Value::Node(self.nodes.node_cell(file, region.id))),
            );
            parent_col.push(
                self.cells
                    .to_bits(Value::Node(self.nodes.node_cell(file, region.parent))),
            );
            indent_col.push(
                self.cells
                    .to_bits(Value::Symbol(self.nodes.word(words, indentation))),
            );
            start_col.push(
                self.cells
                    .to_bits(Value::Number(Integer::from(i64::from(u32::from(
                        region.span.start,
                    ))))),
            );
            end_col.push(
                self.cells
                    .to_bits(Value::Number(Integer::from(i64::from(u32::from(
                        region.span.end,
                    ))))),
            );
            file_col.push(self.cells.to_bits(Value::File(file.file)));
            span_col.push(self.cells.to_bits(Value::Span(region.span)));
        }

        sink.column(id_col);
        sink.column(parent_col);
        sink.column(indent_col);
        sink.column(start_col);
        sink.column(end_col);
        sink.column(file_col);
        sink.column(span_col);

        FileRows::Complete
    }
}

impl<
    I: ryo_language::Instruments,
    L: crate::domain::layout_facts::interface::LayoutFacts,
    N: crate::domain::node_projection::interface::NodeRows
        + crate::domain::node_projection::interface::NodeWords,
    C: Cells,
> IndentRegion for IndentRegionService<I, L, N, C>
{
    fn fill(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        regions: &mut Vec<IndentationRegion>,
        open: &mut Vec<IndentationRegion>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        sink: &mut (impl TableFill + ?Sized),
    ) -> FileRows {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(IndentRegionService.fill)
            )));
        let completeness = self.layout.indent_regions(file, regions, open);
        let answer = self.write_regions(file, regions, words, sink, completeness);
        self.instruments.leave(mark, &[]);
        answer
    }
}

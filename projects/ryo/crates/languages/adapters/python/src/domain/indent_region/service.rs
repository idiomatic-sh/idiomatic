//! Fills Python's named `indent-region` relation into a column sink.

use super::interface::IndentRegion;
use crate::domain::indent_region::constants::INCOMPLETE;
use crate::domain::layout_facts::interface::LayoutFacts as _;
use crate::domain::layout_facts::service::LayoutFactsService;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;

use ryo_language::{
    Cells as _, CellsService, Dictionary, FileRows, Integer, SyntaxCompleteness, TableFill,
    ToolMessage, Value,
};

/// The `indent_region` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct IndentRegionService;

impl IndentRegion for IndentRegionService {
    fn fill(
        &self,
        file: &mut PythonFile<'_>,
        words: &mut Dictionary,
        sink: &mut (impl TableFill + ?Sized),
    ) -> FileRows {
        let regions = &mut file.buffers.regions;
        let open = &mut file.buffers.open_regions;
        if LayoutFactsService.indent_regions(&file.syntax, regions, open)
            == SyntaxCompleteness::Incomplete
        {
            return FileRows::Partial(ToolMessage::from(INCOMPLETE.to_owned()));
        }
        let mut id_col = sink.take();
        let mut parent_col = sink.take();
        let mut indent_col = sink.take();
        let mut start_col = sink.take();
        let mut end_col = sink.take();
        let mut file_col = sink.take();
        let mut span_col = sink.take();

        for region in regions.iter() {
            let indentation =
                NodeService.text_between(&file.syntax, region.span.start, region.indentation_end);
            id_col.push(
                CellsService.to_bits(Value::Node(NodeService.node_cell(&file.syntax, region.id))),
            );
            parent_col.push(CellsService.to_bits(Value::Node(
                NodeService.node_cell(&file.syntax, region.parent),
            )));
            indent_col
                .push(CellsService.to_bits(Value::Symbol(NodeService.word(words, indentation))));
            start_col.push(CellsService.to_bits(Value::Number(Integer::from(i64::from(
                u32::from(region.span.start),
            )))));
            end_col.push(
                CellsService.to_bits(Value::Number(Integer::from(i64::from(u32::from(
                    region.span.end,
                ))))),
            );
            file_col.push(CellsService.to_bits(Value::File(file.syntax.file)));
            span_col.push(CellsService.to_bits(Value::Span(region.span)));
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

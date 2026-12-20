//! Fills Python's named `indent-region` relation into a column sink.
use super::interface::IndentProjectionServicePort;
use super::interface::IndentRegionServicePort;
use super::types::IndentRegionInputs;
use crate::domain::indent_region::constants::INCOMPLETE;
use crate::domain::layout_facts::interface::LayoutFactsServicePort;
use crate::domain::layout_facts::types::{IndentationRegion, IndentationRegions};
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::PointName;
use ryo_language::TableFillServicePort as TableFill;
use ryo_language::Value;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::types::FileRows;

/// The named relation reader selected by a linked walk.
#[derive(Debug)]
pub(super) struct IndentRegionService<I, Source, Out = ()> {
    /// Worker inputs or a borrow of the selected worker.
    source: Source,
    /// Kit selected at provider construction.
    instruments: I,
    /// Destination borrowed by a bound projection.
    sink: Out,
}

impl<
    Voc: NameBatchServicePort,
    I: Instruments,
    G: NodeServicePort,
    L: LayoutFactsServicePort,
    C: Cells,
> IndentRegionService<I, IndentRegionInputs<G, L, C, Voc>>
{
    /// Binds the measuring kit once at link time.
    #[must_use = "returns the named relation reader"]
    pub(super) const fn new(spelling: Voc, nodes: G, layout: L, cells: C, instruments: I) -> Self {
        Self {
            source: IndentRegionInputs {
                spelling,
                nodes,
                layout,
                cells,
            },
            instruments,
            sink: (),
        }
    }
}
impl<'a, I: Instruments, Worker: IndentRegionServicePort<Recorder = I>, Out: ?Sized>
    From<(&'a Worker, &'a mut Out)> for IndentRegionService<&'a I, &'a Worker, &'a mut Out>
{
    fn from((worker, sink): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            source: worker,
            instruments: worker.instruments(),
            sink,
        }
    }
}

impl<
    I: Instruments,
    G: NodeServicePort,
    L: LayoutFactsServicePort,
    C: Cells,
    Voc: NameBatchServicePort,
    Out: TableFill + ?Sized,
> IndentRegionService<&I, &IndentRegionService<I, IndentRegionInputs<G, L, C, Voc>>, &mut Out>
{
    /// Both direct file views and linked walks share the same complete and partial row policy.
    fn write_regions(
        &mut self,
        file: &SyntaxFile<'_>,
        regions: &[IndentationRegion],
        words: &mut Dictionary,
        completeness: SyntaxCompleteness,
    ) -> FileRows {
        let worker = self.source;
        let inputs = &worker.source;
        let sink = &mut *self.sink;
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
                inputs
                    .nodes
                    .text_between(file, region.span.start, region.indentation_end);
            id_col.0.push(
                inputs
                    .cells
                    .to_bits(Value::Node(inputs.nodes.node_cell(file, region.id))),
            );
            parent_col.0.push(
                inputs
                    .cells
                    .to_bits(Value::Node(inputs.nodes.node_cell(file, region.parent))),
            );
            indent_col.0.push(
                inputs
                    .cells
                    .to_bits(Value::Symbol(inputs.spelling.word(words, indentation))),
            );
            start_col
                .0
                .push(
                    inputs
                        .cells
                        .to_bits(Value::Number(Integer::from(i64::from(u32::from(
                            region.span.start,
                        ))))),
                );
            end_col
                .0
                .push(
                    inputs
                        .cells
                        .to_bits(Value::Number(Integer::from(i64::from(u32::from(
                            region.span.end,
                        ))))),
                );
            file_col
                .0
                .push(inputs.cells.to_bits(Value::File(file.file)));
            span_col
                .0
                .push(inputs.cells.to_bits(Value::Span(region.span)));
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
    Voc: NameBatchServicePort,
    I: Instruments,
    G: NodeServicePort,
    L: LayoutFactsServicePort,
    C: Cells,
> IndentRegionServicePort for IndentRegionService<I, IndentRegionInputs<G, L, C, Voc>>
{
    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Projection<'a, Out: TableFill + ?Sized + 'a>
        = IndentRegionService<&'a I, &'a Self, &'a mut Out>
    where
        Self: 'a;
}
impl<
    I: Instruments,
    G: NodeServicePort,
    L: LayoutFactsServicePort,
    C: Cells,
    Voc: NameBatchServicePort,
    Out: TableFill + ?Sized,
> IndentProjectionServicePort
    for IndentRegionService<&I, &IndentRegionService<I, IndentRegionInputs<G, L, C, Voc>>, &mut Out>
{
    fn fill(
        &mut self,
        file: &SyntaxFile<'_>,
        regions: &mut IndentationRegions,
        open: &mut IndentationRegions,
        words: &mut Dictionary,
    ) -> FileRows {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(IndentRegionService.fill)
        )));
        let worker = self.source;
        let completeness = worker.source.layout.indent_regions(file, regions, open);
        let answer = self.write_regions(file, regions, words, completeness);
        self.instruments.leave(mark, &[]);
        answer
    }
}

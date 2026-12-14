//! TypeScript `flow_edge` rows: the edges between the basic blocks of the file's control flow graphs, as the read kept them from `oxc_semantic`'s graph.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::author::concepts::flow::service::FlowWordsService;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};
use ryo_language::{Flow as _, Integer};

/// Reads the `flow-edge` rows of one TypeScript file from the graphs its read kept.
pub(super) struct FlowEdgeItem<I, S> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound syntax reading operations.
    syntax: S,
}

impl<I, S> FlowEdgeItem<I, S> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, syntax: S) -> Self {
        Self {
            instruments,
            syntax,
        }
    }
}

// The engine fills `flow-edge` from the walked file: every edge of the file's control flow graphs, once.
impl<I, S> FillItem for FlowEdgeItem<I, S>
where
    I: Instruments,
    S: SyntaxReadingServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::FlowEdge;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method FlowEdgeItem, self, worker = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::FlowEdge as RelationsItem>::Row;
            let file = &*file;
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = self.syntax.word_sink(words, &mut word_buf);
            let Some(flow) = &file.flow else {
                return;
            };
            let vocabulary = FlowWordsService::new(worker);
            for edge in &flow.edges {
                rows.write(Row {
                    source: Integer::from(i64::from(u32::from(edge.source))),
                    target: Integer::from(i64::from(u32::from(edge.target))),
                    edge_kind: self.syntax.derived(&mut words, vocabulary.flow_edge_word(edge.kind)),
                    ordinal: Integer::from(i64::from(u32::from(edge.ordinal))),
                    file: file.file,
                });
            }
        }
    }
}

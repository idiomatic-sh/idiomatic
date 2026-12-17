//! TypeScript `flow_edge` rows: the edges between the basic blocks of the file's control flow graphs, as the read kept them from `oxc_semantic`'s graph.
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::FlowEdge;
use ryo_language::Integer;
use ryo_language::RelationsItem;
use ryo_language::author::concepts::flow::interface::FlowServicePort;

/// Reads the `flow-edge` rows of one TypeScript file from the graphs its read kept.
pub(super) struct FlowEdgeItem<I, S, F> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound syntax reading operations.
    syntax: S,
    /// Selected vocabulary for graph words.
    vocabulary: F,
}

impl<I, S, F> FlowEdgeItem<I, S, F> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, syntax: S, vocabulary: F) -> Self {
        Self {
            instruments,
            syntax,
            vocabulary,
        }
    }
}

// The engine fills `flow-edge` from the walked file: every edge of the file's control flow graphs, once.
ryo_language::fills! {
    FlowEdgeItem<I, S: SyntaxReadingServicePort<Instruments = I>, F: FlowServicePort> => FlowEdge,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        /// One row of the relation.
        type Row = <FlowEdge as RelationsItem>::Row;
        let file = &*file;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = owner.syntax.word_sink(words, &mut word_buf);
        let Some(flow) = &file.flow else {
            return;
        };
        let vocabulary = &owner.vocabulary;
        for edge in &flow.edges {
            rows.write(Row {
                source: Integer::from(i64::from(u32::from(edge.source))),
                target: Integer::from(i64::from(u32::from(edge.target))),
                edge_kind: owner.syntax.derived(&mut words, vocabulary.flow_edge_word(edge.kind)),
                ordinal: Integer::from(i64::from(u32::from(edge.ordinal))),
                file: file.file,
            });
        }
    }
}

//! TypeScript `flow_step` rows: the steps of the file's basic blocks that are elements, in block order, as the read kept them from `oxc_semantic`'s graph.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::FlowStep;
use ryo_language::Integer;
use ryo_language::RelationsItem;
use ryo_language::author::concepts::flow::interface::FlowServicePort;

/// Reads the `flow-step` rows of one TypeScript file from the graphs its read kept.
pub(super) struct FlowStepItem<I, V, S, F> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound syntax reading operations.
    syntax: S,
    /// Selected vocabulary for graph words.
    vocabulary: F,
}

impl<I, V, S, F> FlowStepItem<I, V, S, F> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, views: V, syntax: S, vocabulary: F) -> Self {
        Self {
            instruments,
            views,
            syntax,
            vocabulary,
        }
    }
}

// The engine fills `flow-step` from the walked file: every step that is a node, once.
ryo_language::fills! {
    FlowStepItem<I, V: FileViewServicePort<Instruments = I>, S: SyntaxReadingServicePort<Instruments = I>, F: FlowServicePort> => FlowStep,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        /// One row of the relation.
        type Row = <FlowStep as RelationsItem>::Row;
        let file = &*file;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = owner.syntax.word_sink(words, &mut word_buf);
        let Some(flow) = &file.flow else {
            return;
        };
        let vocabulary = &owner.vocabulary;
        for step in &flow.steps {
            rows.write(Row {
                block: Integer::from(i64::from(u32::from(step.block))),
                ordinal: Integer::from(i64::from(u32::from(step.ordinal))),
                step_kind: owner.syntax.derived(&mut words, vocabulary.flow_step_word(step.kind)),
                node: owner.views.node_cell(file, step.node),
                file: file.file,
            });
        }
    }
}

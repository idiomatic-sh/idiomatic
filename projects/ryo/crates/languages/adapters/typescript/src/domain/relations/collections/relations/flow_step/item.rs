//! TypeScript `flow_step` rows: the steps of the file's basic blocks that are elements, in block order, as the read kept them from `oxc_semantic`'s graph.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use ryo_language::author::concepts::flow::service::FlowWordsService;
use ryo_language::{Flow as _, Integer};

/// Reads the `flow-step` rows of one TypeScript file from the graphs its read kept.
pub(crate) struct FlowStepItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> FlowStepItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `flow-step` from the walked file: every step that is a node, once.
ryo_language::fills! {
    FlowStepItem<I> => ryo_language::FlowStep, file<'f>(TypeScriptFile<'f, I>) |file, words, rows, worker| {
        /// One row of the relation.
        type Row = <ryo_language::FlowStep as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        let Some(flow) = &file.flow else {
            return;
        };
        let vocabulary = FlowWordsService::new(worker);
        for step in &flow.steps {
            rows.write(Row {
                block: Integer::from(i64::from(u32::from(step.block))),
                ordinal: Integer::from(i64::from(u32::from(step.ordinal))),
                step_kind: SyntaxReadingService.derived(&mut words, vocabulary.flow_step_word(step.kind)),
                node: FileViewService.node_cell(file, step.node),
                file: file.file,
            });
        }
    }
}

//! TypeScript `flow_step` rows: the steps of the file's basic blocks that are elements, in block order, as the read kept them from `oxc_semantic`'s graph.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::author::concepts::flow::service::FlowWordsService;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};
use ryo_language::{Flow as _, Integer};

/// Reads the `flow-step` rows of one TypeScript file from the graphs its read kept.
pub(super) struct FlowStepItem<I, V, S> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound syntax reading operations.
    syntax: S,
}

impl<I, V, S> FlowStepItem<I, V, S> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, views: V, syntax: S) -> Self {
        Self {
            instruments,
            views,
            syntax,
        }
    }
}

// The engine fills `flow-step` from the walked file: every step that is a node, once.
impl<I, V, S> FillItem for FlowStepItem<I, V, S>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::FlowStep;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method FlowStepItem, self, worker = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::FlowStep as RelationsItem>::Row;
            let file = &*file;
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = self.syntax.word_sink(words, &mut word_buf);
            let Some(flow) = &file.flow else {
                return;
            };
            let vocabulary = FlowWordsService::new(worker);
            for step in &flow.steps {
                rows.write(Row {
                    block: Integer::from(i64::from(u32::from(step.block))),
                    ordinal: Integer::from(i64::from(u32::from(step.ordinal))),
                    step_kind: self.syntax.derived(&mut words, vocabulary.flow_step_word(step.kind)),
                    node: self.views.node_cell(file, step.node),
                    file: file.file,
                });
            }
        }
    }
}

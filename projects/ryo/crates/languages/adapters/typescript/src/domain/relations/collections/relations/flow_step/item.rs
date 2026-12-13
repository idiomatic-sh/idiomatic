//! TypeScript `flow_step` rows: the steps of the file's basic blocks that are elements, in block order, as the read kept them from `oxc_semantic`'s graph.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::relations::interface::StepReaders;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use ryo_language::{Flow as _, Integer};

/// Reads the `flow-step` rows of one TypeScript file from the graphs its read kept.
pub(crate) struct FlowStepItem<I>(core::marker::PhantomData<I>);

// The engine fills `flow-step` from the walked file: every step that is a node, once.
ryo_language::fills! {
    FlowStepItem<I> => ryo_language::FlowStep, file('f, TypeScriptFile<'f, I>)
    readers(readers: StepReaders) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::FlowStep as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = readers.syntax().word_sink(words, &mut word_buf);
        let Some(flow) = &file.flow else {
            return;
        };
        let vocabulary = readers.flow();
        for step in &flow.steps {
            rows.write(Row {
                block: Integer::from(i64::from(u32::from(step.block))),
                ordinal: Integer::from(i64::from(u32::from(step.ordinal))),
                step_kind: readers.syntax().derived(&mut words, vocabulary.flow_step_word(step.kind)),
                node: readers.views().node_cell(file, step.node),
                file: file.file,
            });
        }
    }
}

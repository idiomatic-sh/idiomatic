//! TypeScript `flow_block` rows: the basic blocks of the file's control flow graphs, numbered from zero, as the read kept them from `oxc_semantic`'s graph.

use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::Integer;

/// Reads the `flow-block` rows of one TypeScript file from the graphs its read kept.
pub(crate) struct FlowBlockItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> FlowBlockItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `flow-block` from the walked file: every block of the file's control flow graphs, once.
ryo_language::fills! {
    FlowBlockItem<I> => ryo_language::FlowBlock, file<'f>(TypeScriptFile<'f, I>) |file, _words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::FlowBlock as ryo_language::RelationsItem>::Row;
        let Some(flow) = &file.flow else {
            return;
        };
        for (number, block) in flow.blocks.iter().enumerate() {
            rows.write(Row {
                block: Integer::from(i64::try_from(number).unwrap_or(i64::MAX)),
                reachable: block.reachable,
                live: block.live,
                implicit_return: block.implicit_return,
                file: file.file,
            });
        }
    }
}

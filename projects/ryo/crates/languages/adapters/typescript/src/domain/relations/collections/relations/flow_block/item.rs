//! TypeScript `flow_block` rows: the basic blocks of the file's control flow graphs, numbered from zero, as the read kept them from `oxc_semantic`'s graph.
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::FlowBlock;
use ryo_language::Integer;
use ryo_language::RelationsItem;
use ryo_language::SignedCellCount;

/// Reads the `flow-block` rows of one TypeScript file from the graphs its read kept.
pub(super) struct FlowBlockItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> FlowBlockItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `flow-block` from the walked file: every block of the file's control flow graphs, once.
ryo_language::fills! {
    FlowBlockItem<I> => FlowBlock,
    file<'f>(TypeScriptFile<'f>) |file, _words, rows, _kit, owner| {
        /// One row of the relation.
        type Row = <FlowBlock as RelationsItem>::Row;
        let Some(flow) = &file.flow else {
            return;
        };
        for (number, block) in flow.blocks.iter().enumerate() {
            rows.write(Row {
                block: Integer::from(SignedCellCount::from_index(number).0),
                reachable: block.reachable,
                live: block.live,
                implicit_return: block.implicit_return,
                file: file.file,
            });
        }
    }
}

//! TypeScript `flow_block` rows: the basic blocks of the file's control flow graphs, numbered from zero, as the read kept them from `oxc_semantic`'s graph.

use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::Integer;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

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
impl<I> FillItem for FlowBlockItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = ryo_language::FlowBlock;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method FlowBlockItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::FlowBlock as RelationsItem>::Row;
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
}

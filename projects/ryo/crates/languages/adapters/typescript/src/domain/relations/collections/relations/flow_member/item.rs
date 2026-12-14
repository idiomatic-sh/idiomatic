//! TypeScript `flow_member` rows: the block each element of the file's functions is evaluated in, as the read kept them from `oxc_semantic`'s graph.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::Integer;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `flow-member` rows of one TypeScript file from the graphs its read kept.
pub(super) struct FlowMemberItem<I, V> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound file view operations.
    views: V,
}

impl<I, V> FlowMemberItem<I, V> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, views: V) -> Self {
        Self { instruments, views }
    }
}

// The engine fills `flow-member` from the walked file: every node's block, once.
impl<I, V> FillItem for FlowMemberItem<I, V>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::FlowMember;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method FlowMemberItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::FlowMember as RelationsItem>::Row;
            let Some(flow) = &file.flow else {
                return;
            };
            for member in &flow.members {
                rows.write(Row {
                    node: self.views.node_cell(file, member.node),
                    block: Integer::from(i64::from(u32::from(member.block))),
                    file: file.file,
                });
            }
        }
    }
}

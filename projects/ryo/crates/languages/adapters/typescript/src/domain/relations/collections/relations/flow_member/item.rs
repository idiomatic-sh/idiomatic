//! TypeScript `flow_member` rows: the block each element of the file's functions is evaluated in, as the read kept them from `oxc_semantic`'s graph.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::Integer;

/// Reads the `flow-member` rows of one TypeScript file from the graphs its read kept.
pub(crate) struct FlowMemberItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> FlowMemberItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `flow-member` from the walked file: every node's block, once.
ryo_language::fills! {
    FlowMemberItem<I> => ryo_language::FlowMember, file<'f>(TypeScriptFile<'f, I>) |file, _words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::FlowMember as ryo_language::RelationsItem>::Row;
        let Some(flow) = &file.flow else {
            return;
        };
        for member in &flow.members {
            rows.write(Row {
                node: FileViewService.node_cell(file, member.node),
                block: Integer::from(i64::from(u32::from(member.block))),
                file: file.file,
            });
        }
    }
}

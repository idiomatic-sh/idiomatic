//! Parse native source, report frontend diagnostics, and schedule embedded expression writing.

use super::walk::service::SyntaxWalk;
use crate::domain::node_projection::types::WalkBuffers;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::{SyntaxSource, WalkOptions};
use ryo_language::{FileTreeWriter, Position};

/// The `ruff_python_parser` syntax adapter.
#[derive(Debug)]
pub(crate) struct SyntaxRuffPythonParserAdapter<I, W> {
    /// Native parser and tree walk.
    walk: W,
    /// Provider instrumentation.
    instruments: I,
}

impl<I: ryo_language::Instruments, W: SyntaxWalk<I>> SyntaxRuffPythonParserAdapter<I, W> {
    /// Bind the selected parser and measuring kit.
    pub(super) const fn new(walk: W, instruments: I) -> Self {
        Self { walk, instruments }
    }
}

impl<I: ryo_language::Instruments, W: SyntaxWalk<I> + Send + Sync> SyntaxOutboundPort<I>
    for SyntaxRuffPythonParserAdapter<I, W>
{
    fn read(
        &self,
        text: SyntaxSource<'_>,
        options: WalkOptions,
        builder: &mut FileTreeWriter<'_, I>,
        buffers: WalkBuffers,
        on_walked: &mut impl FnMut(
            crate::domain::node_projection::types::Walked<'_, '_, '_, I>,
            &mut Vec<Position>,
        ),
    ) -> WalkBuffers {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxRuffPythonParserAdapter.read)
            )));
        let input = super::walk::service::WalkInput {
            text,
            source_kind: options.source_kind,
            emit_fields: options.emit_fields,
        };
        let walked = self.walk.walked(&input, builder, buffers, on_walked);
        self.instruments.leave(mark, &[]);
        walked
    }
}

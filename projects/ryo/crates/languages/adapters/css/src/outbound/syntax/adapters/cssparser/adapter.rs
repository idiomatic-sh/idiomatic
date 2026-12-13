//! The syntax port, implemented with `cssparser`, Servo's CSS Syntax Level 3 parser.

use super::writer::service::WriteSheet;
use crate::domain::file_view::types::CssScratch;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{FileTreeWriter, SourcePath, SyntaxAcceptance, TreeWrite as _};

/// The `cssparser` syntax adapter.
#[derive(Debug)]
pub(crate) struct SyntaxCssparserAdapter<I, W> {
    /// Measures the entire parse operation.
    instruments: I,
    /// Writes the stylesheet with the selected file, target and source readers.
    writer: W,
}

impl<I: ryo_language::Instruments, W: WriteSheet<I>> SyntaxCssparserAdapter<I, W> {
    /// Bind the selected stylesheet writer and kit.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: WriteSheet<I> + Send + Sync> SyntaxOutboundPort<I>
    for SyntaxCssparserAdapter<I, W>
{
    fn read(
        &self,
        text: SyntaxSource<'_>,
        at: SourcePath<'_>,
        scratch: &mut CssScratch,
        builder: &mut FileTreeWriter<'_, I>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxCssparserAdapter.read)
            )));
        let said = usize::from(self.writer.sheet_into(builder, text, at, scratch));
        builder.set_syntax_acceptance(if said == 0 {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        });
        self.instruments.leave(mark, &[]);
    }
}

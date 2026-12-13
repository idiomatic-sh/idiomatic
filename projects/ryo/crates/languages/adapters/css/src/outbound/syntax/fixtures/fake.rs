//! The fake of the `syntax` port: what the language's tests stand in for it with.

use super::super::interface::SyntaxOutboundPort;
use super::super::types::SyntaxSource;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::types::CssScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::{
    interface::Declarations,
    types::{Field, Kind},
};
use ryo_language::{
    FileTreeWriter, NameText, Offset, SourcePath, SyntaxAcceptance, TreeWrite as _,
};

/// What the language's tests stand in for `syntax` with: it reads any text as a stylesheet holding one comment, whose text is the
/// whole file.
pub(crate) struct SyntaxFake<V, G>(pub(crate) V, pub(crate) G);

impl<I: ryo_language::Instruments, V: FileView + Send + Sync, G: Declarations + Send + Sync>
    SyntaxOutboundPort<I> for SyntaxFake<V, G>
{
    fn read(
        &self,
        text: SyntaxSource<'_>,
        _at: SourcePath<'_>,
        scratch: &mut CssScratch,
        builder: &mut FileTreeWriter<'_, I>,
    ) {
        let end = Offset::from(u32::try_from(text.0.len()).unwrap_or(u32::MAX));
        let start = Offset::from(0_u32);
        let none = self.1.field_bits(Field::None);
        let comment = NameText::from(std::str::from_utf8(text.0).unwrap_or_default());
        builder.enter_node(kind_bits(Kind::Node(Node::Stylesheet)), none, start);
        builder.decoded_token(
            kind_bits(Kind::Extra(Extra::Comment)),
            none,
            start,
            end,
            comment,
        );
        self.0.record(&mut scratch.decodings, start, end, comment);
        builder.leave_node(end);
        builder.set_syntax_acceptance(SyntaxAcceptance::Accepted);
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;

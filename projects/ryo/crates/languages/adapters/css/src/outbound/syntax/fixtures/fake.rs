//! The fake of the `syntax` port: what the language's tests stand in for it with.

use super::super::interface::SyntaxPort;
use super::super::types::SyntaxSource;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::CssScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{field_bits, kind_bits};
use crate::domain::syntax::types::{Field, Kind};
use ryo_language::{
    FileTreeWriter, NameText, Offset, SourcePath, SyntaxAcceptance, TreeWrite as _,
};

/// What the language's tests stand in for `syntax` with: it reads any text as a stylesheet holding one comment, whose text is the
/// whole file.
pub(crate) struct SyntaxFake;

impl<I: ryo_language::Instruments> SyntaxPort<I> for SyntaxFake {
    fn read(
        &self,
        text: SyntaxSource<'_>,
        _at: SourcePath<'_>,
        scratch: &mut CssScratch,
        builder: &mut FileTreeWriter<'_, I>,
    ) {
        let end = Offset::from(u32::try_from(text.0.len()).unwrap_or(u32::MAX));
        let start = Offset::from(0_u32);
        let none = field_bits(Field::None);
        let comment = NameText::from(std::str::from_utf8(text.0).unwrap_or_default());
        builder.enter_node(kind_bits(Kind::Node(Node::Stylesheet)), none, start);
        builder.decoded_token(
            kind_bits(Kind::Extra(Extra::Comment)),
            none,
            start,
            end,
            comment,
        );
        FileViewService::new(
            ryo_language::CellsService,
            crate::fixtures::contract::QuietKit,
        )
        .record(&mut scratch.decodings, start, end, comment);
        builder.leave_node(end);
        builder.set_syntax_acceptance(SyntaxAcceptance::Accepted);
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;

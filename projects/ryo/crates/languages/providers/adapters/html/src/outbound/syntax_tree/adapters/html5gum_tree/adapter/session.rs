//! Session entry point (`open_tree`) for the flat-arena `html5gum_tree` adapter.

use super::{
    BOM, HtmlDialect, HtmlParseView, HtmlPoint, HtmlTreeSessionService, SourceText,
    SyntaxTreeViewServicePort as _, parse, schemas,
};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{Instruments, NameText, Offset, SyntaxAcceptance};

impl<I, C> SyntaxTreeSessionServicePort for HtmlTreeSessionService<'_, I, C>
where
    I: Instruments,
    C: TreeConsumerServicePort,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let dialect = HtmlDialect::from(file);
        if dialect == HtmlDialect::Unsupported {
            return Err(WalkError::Unsupported);
        }
        let bytes = <&[u8]>::from(source);
        let source_len = schemas::validate_source_len(bytes.len())?;
        let Ok(full_text) = str::from_utf8(bytes) else {
            return Err(WalkError::Rejected);
        };
        let body_text = full_text.strip_prefix(BOM).unwrap_or(full_text);
        let Ok(bom_len) = u32::try_from(full_text.len().saturating_sub(body_text.len())) else {
            return Err(WalkError::Library);
        };
        let bom = Offset::from(bom_len);

        self.adapter
            .instruments
            .measure(HtmlPoint::Parse.into(), || {
                parse::parse_document(
                    SourceText(body_text),
                    bom,
                    source_len,
                    &mut self.storage.arena,
                );
            });

        let walk_result = {
            let view = self.adapter.view(HtmlParseView {
                arena: &self.storage.arena,
                source: SourceText(body_text),
                bom,
                source_len,
            });
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        self.storage.arena.clear_and_trim();
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

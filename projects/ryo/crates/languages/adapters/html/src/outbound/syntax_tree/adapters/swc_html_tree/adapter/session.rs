//! Session entry point (`open_tree`) for the HTML5 syntax-tree adapter.

use super::{
    ATOM_GC_THRESHOLD_BYTES, BOM, HtmlDialect, HtmlParseView, HtmlPoint, HtmlTreeSessionService,
    SourceText, SyntaxTreeViewServicePort as _, schemas, tokens,
};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{ByteSpan, Instruments, NameText, Offset, SyntaxAcceptance};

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

        self.storage.tokens.clear_and_trim();

        let (parsed, parse_errors) = self
            .adapter
            .instruments
            .measure(HtmlPoint::Parse.into(), || {
                tokens::parse_document(SourceText(body_text))
            });

        let mut document = match parsed {
            Ok(doc) => doc,
            Err(err) => {
                drop(parse_errors);
                let span = err.into_inner().0;
                self.consumer
                    .syntax_diagnostic(schemas::span_to_byte_span(span, bom));
                if bytes.len() >= ATOM_GC_THRESHOLD_BYTES {
                    swc_atoms::hstr::global_atom_store_gc();
                }
                return Err(WalkError::Rejected);
            }
        };

        let diagnostics: Vec<ByteSpan> = parse_errors
            .into_iter()
            .map(|err| schemas::span_to_byte_span(err.into_inner().0, bom))
            .collect();

        let walk_result = {
            let view = self.adapter.view(HtmlParseView {
                document: &document,
                tokens: &mut self.storage.tokens,
                diagnostics: &diagnostics,
                source: SourceText(body_text),
                bom,
                source_len,
            });
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        drop(diagnostics);
        // Iteratively dismantle the AST before dropping `document` so `swc_html_ast`'s derived
        // recursive `Drop` cannot overflow a bounded stack on deeply nested HTML.
        let mut pending = core::mem::take(&mut document.children);
        while let Some(child) = pending.pop() {
            if let swc_html_ast::Child::Element(mut elem) = child {
                pending.append(&mut elem.children);
                if let Some(mut frag) = elem.content.take() {
                    pending.append(&mut frag.children);
                }
            }
        }
        drop(document);
        self.storage.tokens.clear_and_trim();
        if bytes.len() >= ATOM_GC_THRESHOLD_BYTES {
            swc_atoms::hstr::global_atom_store_gc();
        }
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

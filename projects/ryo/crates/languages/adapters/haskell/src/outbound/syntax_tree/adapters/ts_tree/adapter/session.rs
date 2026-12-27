//! Session entry point (`open_tree`) for the Haskell syntax-tree adapter.

use super::{
    SourceText, SyntaxTreeViewServicePort as _, TreePoint, TsParseView, TsTreeSessionService,
    schemas,
};
use crate::domain::node::interface::NodeServicePort;
use crate::settings::HaskellEdition;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{ByteSpan, Flag, Instruments, NameText, Offset, SyntaxAcceptance};
use std::borrow::Cow;

impl<I, G, F, S, C> SyntaxTreeSessionServicePort for TsTreeSessionService<'_, I, G, F, S, C>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
    C: TreeConsumerServicePort,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if file.0.as_bytes().contains(&0_u8) {
            return Err(WalkError::Library);
        }
        match self.adapter.settings.edition() {
            HaskellEdition::Haskell98
            | HaskellEdition::Haskell2010
            | HaskellEdition::Ghc2021
            | HaskellEdition::Ghc2024 => {}
        }
        let bytes = <&[u8]>::from(source);
        let source_len = match u32::try_from(bytes.len()) {
            Ok(len) => Offset::from(len),
            Err(err) => {
                debug_assert!(
                    !err.to_string().is_empty(),
                    "integer conversion error must carry a diagnostic"
                );
                return Err(WalkError::Library);
            }
        };
        let text = schemas::readable(source);
        let utf8_valid = if matches!(text, Cow::Borrowed(_)) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let kit = &self.adapter.instruments;
        let parsed = {
            let parser = schemas::ensure_parser(self.storage, &self.adapter.language)?;
            kit.measure(TreePoint::Parse.into(), || {
                parser.parse(text.as_ref(), None)
            })
        };
        let Some(tree) = parsed else {
            schemas::reset_storage(self.storage, bytes.len());
            return Err(WalkError::Library);
        };
        schemas::collect_syntax_errors(&tree, &mut self.storage.diagnostics);
        for span in &self.storage.diagnostics {
            self.consumer.syntax_diagnostic(*span);
        }
        if utf8_valid == Flag::Lowered || !self.storage.diagnostics.is_empty() {
            drop(tree);
            schemas::reset_storage(self.storage, bytes.len());
            return Ok(SyntaxAcceptance::Rejected);
        }
        let walk_result = {
            let view = self.adapter.view(TsParseView {
                tree: &tree,
                source: SourceText(text.as_ref()),
                source_len,
                comments: &mut self.storage.comments,
            });
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        drop(tree);
        schemas::reset_storage(self.storage, bytes.len());
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

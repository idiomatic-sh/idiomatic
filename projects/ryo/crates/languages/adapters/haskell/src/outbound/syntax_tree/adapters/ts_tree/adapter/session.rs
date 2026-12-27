//! Session entry point (`open_tree`) for the standalone `ryo_parser_haskell` syntax-tree adapter.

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
use ryo_language::{ByteSpan, Instruments, NameText, Offset, SyntaxAcceptance};
use ryo_parser::{ParseError, ParserSessionServicePort as _, ParserSource};
use ryo_parser_haskell::{HaskellParser, HaskellParserSession};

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
        let source_len = Offset::from(schemas::try_usize_to_u32(bytes.len())?);
        let Ok(text) = core::str::from_utf8(bytes) else {
            schemas::reset_storage(self.storage);
            return Err(WalkError::Rejected);
        };

        schemas::reset_storage(self.storage);
        let parse_res = self
            .adapter
            .instruments
            .measure(TreePoint::Parse.into(), || {
                let mut session =
                    HaskellParserSession::from((&HaskellParser, &mut self.storage.parser));
                session
                    .parse(ParserSource::from(text))
                    .map(|parsed| parsed.extra)
            });

        let summary = match parse_res {
            Ok(summary) => summary,
            Err(ParseError::Syntax { start, end, .. }) => {
                self.storage.diagnostics.push(ByteSpan {
                    start: Offset::from(start),
                    end: Offset::from(end),
                });
                for span in &self.storage.diagnostics {
                    self.consumer.syntax_diagnostic(*span);
                }
                schemas::reset_storage(self.storage);
                return Err(WalkError::Rejected);
            }
            Err(
                ParseError::SourceTooLarge { .. }
                | ParseError::NodeIndexOverflow { .. }
                | ParseError::UnbalancedBuilderFrame { .. }
                | ParseError::UnclosedBuilderFrames { .. }
                | ParseError::EmptyTree
                | ParseError::InvalidTree(_),
            ) => {
                schemas::reset_storage(self.storage);
                return Err(WalkError::Library);
            }
        };

        let token_kinds = schemas::build_token_mask(summary);
        let walk_result = {
            let Ok(tree) = self.storage.parser.tree() else {
                schemas::reset_storage(self.storage);
                return Err(WalkError::Library);
            };
            let view = self.adapter.view(TsParseView {
                nodes: tree.as_slice(),
                tokens: self.storage.parser.tokens(),
                comment_spans: self.storage.parser.comment_spans(),
                token_kinds,
                source: SourceText(text),
                source_len,
                comments: &mut self.storage.comments,
            });
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        schemas::reset_storage(self.storage);
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

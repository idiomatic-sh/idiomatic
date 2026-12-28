//! Session entry point (`open_tree`) for the Rust syntax-tree adapter.

use super::{
    GreenBuildOutcome, GreenView, PreparedView, RaTreePoint, RepairedInput, SyntaxTreeRaTreeReader,
    SyntaxTreeViewServicePort as _, traversal,
};
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::syntax::types::LexemeText;
use ra_ap_parser::{LexedStr, TopEntryPoint};
use ra_ap_syntax::Edition;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{ByteSpan, Instruments, NameText, SyntaxAcceptance};

impl<I, F, B, S, C> SyntaxTreeSessionServicePort for SyntaxTreeRaTreeReader<'_, I, F, B, S, C>
where
    I: Instruments,
    F: FieldsServicePort,
    B: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
    C: TreeConsumerServicePort,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if file.0.as_bytes().contains(&0) {
            return Err(WalkError::Library);
        }
        let (repaired_text, bom) = match traversal::prepare_source(source, self.storage)? {
            RepairedInput::RejectedAt(span) => {
                self.consumer.syntax_diagnostic(span);
                traversal::reset_storage(self.storage);
                return Ok(SyntaxAcceptance::Rejected);
            }
            RepairedInput::Borrowed { full, bom } => (full.0, bom),
            RepairedInput::InStorage { bom } => (self.storage.repaired.0.as_str(), bom),
        };
        let mut text = repaired_text;
        if let Some(sub) = repaired_text.get(usize::try_from(u32::from(bom)).unwrap_or(0)..) {
            text = sub;
        }
        let kit = &self.adapter.instruments;
        let lexed = kit.measure(RaTreePoint::Lex.into(), || {
            LexedStr::new(Edition::CURRENT, text)
        });
        if let traversal::NestingCheck::ExceededAt(span) =
            traversal::check_delimiter_nesting(LexemeText(text), &lexed, bom)
        {
            self.consumer.syntax_diagnostic(span);
            traversal::reset_storage(self.storage);
            return Ok(SyntaxAcceptance::Rejected);
        }
        let output = kit.measure(RaTreePoint::Parse.into(), || {
            TopEntryPoint::SourceFile.parse(&lexed.to_input(Edition::CURRENT))
        });
        let (parsed, token_kinds) = match kit.measure(RaTreePoint::BuildGreen.into(), || {
            traversal::build_green(&lexed, &output)
        }) {
            GreenBuildOutcome::Incomplete => {
                traversal::reset_storage(self.storage);
                return Err(WalkError::Library);
            }
            GreenBuildOutcome::Rejected => {
                traversal::reset_storage(self.storage);
                return Ok(SyntaxAcceptance::Rejected);
            }
            GreenBuildOutcome::Ready {
                parsed,
                token_kinds,
            } => (parsed, token_kinds),
        };
        let root_syntax = parsed.syntax_node();
        drop(parsed);
        let green = root_syntax.green();
        let tree = self.view(PreparedView {
            root: GreenView(green),
            source: LexemeText(repaired_text),
            bom,
            token_kinds,
        });
        let walk_result = C::Walk::from((&mut *self.consumer, &tree)).run();
        traversal::reset_storage(self.storage);
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

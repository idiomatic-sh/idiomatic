//! Per-file `tree-sitter-go` session and view binding for `ts_go`.

use super::super::constants::BOM;
use super::super::schemas;
use super::super::types::{
    ParserSlot, SourceText, TsGoPoint, TsGoStorage, TsGoTreeInput, TsGoViewSpec,
};
use super::{SyntaxTreeTsGoAdapter, TsGoTreeService};
use crate::domain::syntax::types::GoFileRecognition;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{ByteSpan, Instruments, NameText, Offset, SyntaxAcceptance};
use tree_sitter::Parser;

/// Internal view-binding contract mapping `TsGoSessionService` to its borrowed tree view.
trait SyntaxTreeViewServicePort<'a> {
    /// Borrowed read-only syntax tree implementation for one parsed Go file.
    type View<'ast>: SyntaxTreeServicePort
    where
        'a: 'ast;

    /// Bind one parsed Go tree into the session's associated `SyntaxTreeServicePort`.
    fn view<'ast>(&self, spec: TsGoViewSpec<'ast>) -> Self::View<'ast>
    where
        'a: 'ast;
}

/// Per-file session borrowing the adapter, engine consumer, and reusable `tree_sitter::Parser`.
pub(in super::super) struct TsGoSessionService<'a, I, F, S, C> {
    /// Owning adapter carrying instruments and lookup tables.
    adapter: &'a SyntaxTreeTsGoAdapter<I, F, S>,
    /// Downstream engine consumer walking the borrowed live tree.
    consumer: &'a mut C,
    /// Reusable worker-local parser storage.
    storage: &'a mut TsGoStorage,
}

impl<'a, I, F, S, C>
    From<(
        &'a SyntaxTreeTsGoAdapter<I, F, S>,
        &'a mut C,
        &'a mut TsGoStorage,
    )> for TsGoSessionService<'a, I, F, S, C>
{
    fn from(
        (adapter, consumer, storage): (
            &'a SyntaxTreeTsGoAdapter<I, F, S>,
            &'a mut C,
            &'a mut TsGoStorage,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer,
            storage,
        }
    }
}

impl<'a, I, F, S, C> SyntaxTreeViewServicePort<'a> for TsGoSessionService<'a, I, F, S, C>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type View<'ast>
        = TsGoTreeService<'ast, I, F, S>
    where
        'a: 'ast;

    fn view<'ast>(&self, spec: TsGoViewSpec<'ast>) -> Self::View<'ast>
    where
        'a: 'ast,
    {
        Self::View::from(TsGoTreeInput {
            root: spec.root,
            source: spec.source,
            bom: spec.bom,
            tables: &self.adapter.tables,
            instruments: &self.adapter.instruments,
            make_scope: &self.adapter.make_scope,
        })
    }
}

/// Obtain or initialize the reusable `tree-sitter-go` parser inside worker storage.
fn ensure_parser(storage: &mut TsGoStorage) -> Result<&mut Parser, WalkError> {
    if matches!(storage.parser, ParserSlot::Uninitialized) {
        let mut parser = Parser::new();
        if parser.set_language(&schemas::go_language()).is_err() {
            return Err(WalkError::Library);
        }
        storage.parser = ParserSlot::Ready(parser);
    }
    match &mut storage.parser {
        ParserSlot::Ready(parser) => Ok(parser),
        ParserSlot::Uninitialized => Err(WalkError::Library),
    }
}

/// Reset parser state between files so worker storage stays bounded.
fn reset_storage(storage: &mut TsGoStorage) {
    if let ParserSlot::Ready(parser) = &mut storage.parser {
        parser.reset();
    }
}

impl<I, F, S, C> SyntaxTreeSessionServicePort for TsGoSessionService<'_, I, F, S, C>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
    C: TreeConsumerServicePort,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if GoFileRecognition::from(file) == GoFileRecognition::Unsupported {
            return Err(WalkError::Unsupported);
        }
        let raw_bytes: &[u8] = source.into();
        let Offset(_) = schemas::validate_source_len(raw_bytes.len())?;
        let Ok(full_text) = str::from_utf8(raw_bytes) else {
            return Err(WalkError::Rejected);
        };
        let body_text = full_text.strip_prefix(BOM).unwrap_or(full_text);
        let Ok(bom_len) = u32::try_from(full_text.len().saturating_sub(body_text.len())) else {
            return Err(WalkError::Library);
        };
        let bom = Offset::from(bom_len);

        let parsed = {
            let parser = ensure_parser(self.storage)?;
            self.adapter
                .instruments
                .measure(TsGoPoint::Parse.into(), || parser.parse(body_text, None))
        };
        let Some(tree) = parsed else {
            reset_storage(self.storage);
            return Err(WalkError::Library);
        };
        let root = tree.root_node();
        if root.has_error() {
            let mut spans = Vec::new();
            let err_result = schemas::collect_parse_errors(root, bom, &mut spans);
            if let Err(err) = err_result {
                drop(tree);
                reset_storage(self.storage);
                return Err(err);
            }
            for span in spans {
                self.consumer.syntax_diagnostic(span);
            }
            drop(tree);
            reset_storage(self.storage);
            return Err(WalkError::Rejected);
        }

        let view = self.view(TsGoViewSpec {
            root,
            source: SourceText(body_text),
            bom,
        });
        let walk_result = C::Walk::from((&mut *self.consumer, &view)).run();
        drop(view);
        drop(tree);
        reset_storage(self.storage);
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

//! Per-file `tree-sitter-go` session and view binding for `ts_go`.

use super::super::constants::{BOM, COMMENTS_RETAIN_CAP, PARSER_DROP_THRESHOLD_BYTES};
use super::super::passes::bindings_scope;
use super::super::schemas;
use super::super::types::{
    ParserSlot, SourceText, TsGoPoint, TsGoStorage, TsGoTreeInput, TsGoViewSpec,
};
use super::{SyntaxTreeTsGoAdapter, TsGoTreeService};
use crate::domain::syntax::types::GoFileRecognition;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{Instruments, NameText, Offset, SyntaxAcceptance};
use tree_sitter::Parser;

/// Internal view-binding contract mapping `SyntaxTreeTsGoAdapter` to its borrowed tree view.
trait SyntaxTreeViewServicePort {
    /// Borrowed read-only syntax tree implementation for one parsed Go file.
    type View<'ast>: SyntaxTreeServicePort
    where
        Self: 'ast;

    /// Bind one parsed Go tree into the adapter's associated `SyntaxTreeServicePort`.
    fn view<'ast>(&'ast self, spec: TsGoViewSpec<'ast>) -> Self::View<'ast>;
}

/// Per-file session borrowing the adapter, engine consumer, and reusable worker storage.
pub(in super::super) struct TsGoSessionService<'a, I, C> {
    /// Owning adapter carrying instruments and lookup tables.
    adapter: &'a SyntaxTreeTsGoAdapter<I>,
    /// Downstream engine consumer walking the borrowed live tree.
    consumer: &'a mut C,
    /// Reusable worker-local parser and bounded analysis scratch.
    storage: &'a mut TsGoStorage,
}

impl<'a, I, C> From<(&'a SyntaxTreeTsGoAdapter<I>, &'a mut C, &'a mut TsGoStorage)>
    for TsGoSessionService<'a, I, C>
{
    fn from(
        (adapter, consumer, storage): (
            &'a SyntaxTreeTsGoAdapter<I>,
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

impl<I> SyntaxTreeViewServicePort for SyntaxTreeTsGoAdapter<I>
where
    I: Instruments,
{
    type View<'ast>
        = TsGoTreeService<'ast, I>
    where
        Self: 'ast;

    fn view<'ast>(&'ast self, spec: TsGoViewSpec<'ast>) -> Self::View<'ast> {
        Self::View::from(TsGoTreeInput {
            root: spec.root,
            source: spec.source,
            bom: spec.bom,
            tables: &self.tables,
            instruments: &self.instruments,
            bindings: spec.bindings,
            comments: spec.comments,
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

/// Reset parser and bounded scratch buffers between files so worker memory stays capped.
fn reset_storage(storage: &mut TsGoStorage, source_bytes: usize) {
    let TsGoStorage {
        parser,
        bindings,
        comments,
    } = storage;
    if source_bytes > PARSER_DROP_THRESHOLD_BYTES {
        *parser = ParserSlot::Uninitialized;
    } else if let ParserSlot::Ready(active_parser) = parser {
        active_parser.reset();
    } else {
        // Parser was not initialized.
    }
    bindings_scope::reset_bindings_buf(bindings);
    comments.clear();
    comments.shrink_to(COMMENTS_RETAIN_CAP);
}

impl<I, C> SyntaxTreeSessionServicePort for TsGoSessionService<'_, I, C>
where
    I: Instruments,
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
        let body_len = body_text.len();

        let parsed = {
            let parser = ensure_parser(self.storage)?;
            self.adapter
                .instruments
                .measure(TsGoPoint::Parse.into(), || parser.parse(body_text, None))
        };
        let Some(tree) = parsed else {
            reset_storage(self.storage, body_len);
            return Err(WalkError::Library);
        };
        let root = tree.root_node();
        if root.has_error() {
            let mut spans = Vec::new();
            let err_result = schemas::collect_parse_errors(root, bom, &mut spans);
            if let Err(err) = err_result {
                drop(tree);
                reset_storage(self.storage, body_len);
                return Err(err);
            }
            for span in spans {
                self.consumer.syntax_diagnostic(span);
            }
            drop(tree);
            reset_storage(self.storage, body_len);
            return Err(WalkError::Rejected);
        }

        let walk_result = {
            let view = self.adapter.view(TsGoViewSpec {
                root,
                source: SourceText(body_text),
                bom,
                bindings: &mut self.storage.bindings,
                comments: &mut self.storage.comments,
            });
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        drop(tree);
        reset_storage(self.storage, body_len);
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

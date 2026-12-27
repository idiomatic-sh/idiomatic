//! Per-file pure-Rust flat Go parser session and bounded worker storage reuse.

use super::super::constants::{
    BOM, COMMENTS_RETAIN_CAP, DRAFT_RETAIN_CAP, NODES_RETAIN_CAP, TOKENS_RETAIN_CAP,
};
use super::super::passes::{bindings_scope, parser};
use super::super::schemas;
use super::super::types::{SourceText, TsGoPoint, TsGoStorage, TsGoTreeInput, TsGoViewSpec};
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

/// Internal view-binding contract mapping `SyntaxTreeTsGoAdapter` to its borrowed tree view.
trait SyntaxTreeViewServicePort {
    /// Borrowed read-only syntax tree implementation for one parsed Go file.
    type View<'ast>: SyntaxTreeServicePort
    where
        Self: 'ast;

    /// Bind one parsed flat Go tree into the adapter's associated `SyntaxTreeServicePort`.
    fn view<'ast>(&'ast self, spec: TsGoViewSpec<'ast>) -> Self::View<'ast>;
}

/// Per-file session borrowing the adapter, engine consumer, and reusable worker storage.
pub(in super::super) struct TsGoSessionService<'a, I, C> {
    /// Owning adapter carrying instruments.
    adapter: &'a SyntaxTreeTsGoAdapter<I>,
    /// Downstream engine consumer walking the borrowed live tree.
    consumer: &'a mut C,
    /// Reusable worker-local flat AST, token, draft, and bounded analysis scratch.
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

impl<I: Instruments> SyntaxTreeViewServicePort for SyntaxTreeTsGoAdapter<I> {
    type View<'ast>
        = TsGoTreeService<'ast, I>
    where
        Self: 'ast;

    fn view<'ast>(&'ast self, spec: TsGoViewSpec<'ast>) -> Self::View<'ast> {
        Self::View::from(TsGoTreeInput {
            nodes: spec.nodes,
            tokens: spec.tokens,
            token_kinds: spec.token_kinds,
            source: spec.source,
            bom: spec.bom,
            instruments: &self.instruments,
            bindings: spec.bindings,
            comments: spec.comments,
        })
    }
}

impl TsGoStorage {
    /// Clear and cap every worker-local buffer between files so RSS stays tightly bounded.
    fn reset(&mut self) {
        self.nodes.clear();
        if self.nodes.capacity() > NODES_RETAIN_CAP {
            self.nodes.shrink_to(NODES_RETAIN_CAP);
        }
        self.tokens.clear();
        if self.tokens.capacity() > TOKENS_RETAIN_CAP {
            self.tokens.shrink_to(TOKENS_RETAIN_CAP);
        }
        self.draft.clear();
        if self.draft.capacity() > DRAFT_RETAIN_CAP {
            self.draft.shrink_to(DRAFT_RETAIN_CAP);
        }
        bindings_scope::reset_bindings_buf(&mut self.bindings);
        self.comments.clear();
        if self.comments.capacity() > COMMENTS_RETAIN_CAP {
            self.comments.shrink_to(COMMENTS_RETAIN_CAP);
        }
    }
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

        self.storage.reset();
        let parse_res = self
            .adapter
            .instruments
            .measure(TsGoPoint::Parse.into(), || {
                parser::parse_into_flat(SourceText(body_text), bom, self.storage)
            });

        // Release oversized draft capacity immediately before walking to minimize peak RSS.
        self.storage.draft.clear();
        if self.storage.draft.capacity() > DRAFT_RETAIN_CAP {
            self.storage.draft.shrink_to(DRAFT_RETAIN_CAP);
        }

        let token_kinds = match parse_res {
            Ok(mask) => mask,
            Err(err_span) => {
                self.consumer.syntax_diagnostic(err_span);
                self.storage.reset();
                return Err(WalkError::Rejected);
            }
        };

        let walk_result = {
            let view = self.adapter.view(TsGoViewSpec {
                nodes: self.storage.nodes.as_slice(),
                tokens: self.storage.tokens.as_slice(),
                token_kinds,
                source: SourceText(body_text),
                bom,
                bindings: &mut self.storage.bindings,
                comments: &mut self.storage.comments,
            });
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        self.storage.reset();
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

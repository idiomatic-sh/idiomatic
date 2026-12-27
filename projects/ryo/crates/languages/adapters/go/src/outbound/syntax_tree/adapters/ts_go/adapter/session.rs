//! Per-file standalone `ryo_parser_go` session wiring and bounded worker storage reuse.

use super::super::constants::COMMENTS_RETAIN_CAP;
use super::super::passes::bindings_scope;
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
use ryo_language::{ByteSpan, Instruments, NameText, Offset, SyntaxAcceptance};
use ryo_parser::{
    ParseError, ParserSessionServicePort as _, ParserSource, ParserStorageServicePort as _,
};
use ryo_parser_go::{GoParser, GoParserSession};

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
    /// Reusable worker-local parser, binding, and comment scratch.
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
            root_node: spec.root_node,
            parents: spec.parents,
            operators: spec.operators,
            tokens: spec.tokens,
            token_kinds: spec.token_kinds,
            source: spec.source,
            instruments: &self.instruments,
            bindings: spec.bindings,
            comments: spec.comments,
        })
    }
}

impl TsGoStorage {
    /// Clear and cap every worker-local buffer between files so RSS stays tightly bounded.
    fn reset(&mut self) {
        self.parser.reset_storage();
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
        if u32::try_from(raw_bytes.len()).is_err() {
            return Err(WalkError::Library);
        }
        let Ok(full_text) = str::from_utf8(raw_bytes) else {
            return Err(WalkError::Rejected);
        };

        self.storage.reset();
        let parse_res = self
            .adapter
            .instruments
            .measure(TsGoPoint::Parse.into(), || {
                let mut session = GoParserSession::from((&GoParser, &mut self.storage.parser));
                session
                    .parse(ParserSource::from(full_text))
                    .map(|parsed| parsed.extra)
            });

        let summary = match parse_res {
            Ok(summary) => summary,
            Err(ParseError::Syntax { start, end, .. }) => {
                self.consumer.syntax_diagnostic(ByteSpan {
                    start: Offset::from(start),
                    end: Offset::from(end),
                });
                self.storage.reset();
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
                self.storage.reset();
                return Err(WalkError::Library);
            }
        };

        let token_kinds = schemas::build_token_mask(summary);
        let walk_result = {
            let Ok(tree) = self.storage.parser.tree() else {
                self.storage.reset();
                return Err(WalkError::Library);
            };
            let Ok(&root_node) = tree.root() else {
                self.storage.reset();
                return Err(WalkError::Library);
            };
            let view = self.adapter.view(TsGoViewSpec {
                nodes: tree.as_slice(),
                root_node,
                parents: self.storage.parser.parents(),
                operators: self.storage.parser.operators(),
                tokens: self.storage.parser.tokens(),
                token_kinds,
                source: SourceText(full_text),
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

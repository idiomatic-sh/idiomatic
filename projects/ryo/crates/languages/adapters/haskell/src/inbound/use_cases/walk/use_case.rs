//! Zero-shadow-tree Haskell provider implementing `SyntaxTreeProviderServicePort` and `PolicyServicePort`.

use crate::domain::syntax::interface::SyntaxServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Disposition, ScopedAnnotation, SuppressionRequest,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    ProviderCapabilities, SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::{NameText, SuppressionKind, SyntaxAcceptance};

/// Haskell language provider lending live `tree-sitter-haskell` syntax trees.
#[derive(Clone, Debug)]
pub(super) struct WalkUseCaseImpl<Y, Tr> {
    /// Static Haskell grammar vocabulary service.
    syntax: Y,
    /// Zero-shadow-tree `tree-sitter-haskell` parser adapter.
    tree: Tr,
}

impl<Y, Tr> WalkUseCaseImpl<Y, Tr> {
    /// Bind the vocabulary service and tree adapter once.
    pub(super) const fn new(syntax: Y, tree: Tr) -> Self {
        Self { syntax, tree }
    }
}

/// Borrowed tree session forwarding directly to `SyntaxTreeOutboundPort`.
pub(super) struct TreeSessionService<'a, W, C>
where
    W: SyntaxTreeProviderServicePort,
    C: TreeConsumerServicePort,
{
    /// Owning provider lending its syntax-tree adapter.
    worker: &'a W,
    /// Downstream engine consumer receiving the live tree.
    consumer: &'a mut C,
    /// Worker-local reusable parse scratch.
    storage: &'a mut W::Storage,
}

impl<'a, W, C> From<(&'a W, &'a mut C, &'a mut W::Storage)> for TreeSessionService<'a, W, C>
where
    W: SyntaxTreeProviderServicePort,
    C: TreeConsumerServicePort + 'a,
{
    fn from((worker, consumer, storage): (&'a W, &'a mut C, &'a mut W::Storage)) -> Self {
        Self {
            worker,
            consumer,
            storage,
        }
    }
}

impl<Y, Tr> SyntaxTreeProviderServicePort for WalkUseCaseImpl<Y, Tr>
where
    Y: SyntaxServicePort,
    Tr: SyntaxTreeOutboundPort,
{
    type Storage = Tr::Storage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = TreeSessionService<'a, Self, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        self.tree.storage()
    }

    fn grammar(&self) -> WalkVocabulary {
        self.syntax.vocabulary()
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.tree.capabilities()
    }

    fn provider_identity(&self) -> String {
        self.tree.provider_identity()
    }
}

impl<Y, Tr, C> SyntaxTreeSessionServicePort for TreeSessionService<'_, WalkUseCaseImpl<Y, Tr>, C>
where
    Y: SyntaxServicePort,
    Tr: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let mut inner =
            Tr::Session::from((&self.worker.tree, &mut *self.consumer, &mut *self.storage));
        inner.open_tree(file, source)
    }
}

/// Comment suppression policies belong to the pack. Haskell has no Rust-style attribute suppression.
impl<Y, Tr> PolicyServicePort for WalkUseCaseImpl<Y, Tr> {
    type Facts = ();

    fn prepare(
        &self,
        source: ByteSlice<'_>,
        annotations: &[ScopedAnnotation],
        (): &mut Self::Facts,
    ) {
        let source_len = <&[u8]>::from(source).len();
        debug_assert!(
            annotations
                .iter()
                .all(|annotation| usize::try_from(u32::from(annotation.span.end))
                    .unwrap_or(usize::MAX)
                    <= source_len),
            "annotation span must lie within source bounds"
        );
    }

    fn decide(&self, (): &Self::Facts, request: SuppressionRequest<'_>) -> Disposition {
        match request.kind {
            SuppressionKind::Attributes => Disposition::Publish,
        }
    }
}

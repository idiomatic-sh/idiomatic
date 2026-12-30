//! Zero-shadow-tree Haskell provider implementing `SyntaxTreeProviderServicePort`.

use crate::domain::syntax::interface::SyntaxServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::outbound::syntax_tree::types::HsSessionState;
use ryo_language::ProviderCapabilities;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::{
    ProviderIdentity, TreeSessionContext,
};
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::{NameText, SyntaxAcceptance};

/// Haskell language provider lending live flat-preorder Haskell syntax trees.
#[derive(Clone, Debug)]
pub(super) struct WalkUseCaseImpl<Y, Tr> {
    /// Static Haskell grammar vocabulary service.
    syntax: Y,
    /// Pure-Rust flat-preorder Haskell parser adapter.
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

impl<'a, W, C> From<(&'a W, TreeSessionContext<'a, C, W::Storage>)> for TreeSessionService<'a, W, C>
where
    W: SyntaxTreeProviderServicePort,
    C: TreeConsumerServicePort + 'a,
{
    fn from((worker, context): (&'a W, TreeSessionContext<'a, C, W::Storage>)) -> Self {
        Self {
            worker,
            consumer: context.consumer,
            storage: context.storage,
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

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(self.tree.provider_identity())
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
        let mut inner = Tr::Session::from((
            &self.worker.tree,
            HsSessionState {
                consumer: &mut *self.consumer,
                storage: &mut *self.storage,
            },
        ));
        inner.open_tree(file, source)
    }
}

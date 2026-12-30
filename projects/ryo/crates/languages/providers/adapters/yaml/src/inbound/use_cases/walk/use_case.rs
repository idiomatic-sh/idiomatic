//! Zero-shadow-tree YAML provider implementing `SyntaxTreeProviderServicePort`.

use crate::domain::syntax::interface::SyntaxServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::outbound::syntax_tree::types::YamlSessionState;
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
use ryo_language::{Instruments, NameText, SyntaxAcceptance};

/// YAML 1.2 language provider lending live zero-copy `tree-sitter-yaml` syntax trees.
#[derive(Clone, Debug)]
pub(super) struct WalkUseCaseImpl<I, Tr, Sy> {
    /// Worker instrumentation kit.
    instruments: I,
    /// Native syntax-tree outbound adapter.
    tree: Tr,
    /// Static YAML grammar vocabulary service.
    syntax: Sy,
}

impl<I, Tr, Sy> WalkUseCaseImpl<I, Tr, Sy> {
    /// Bind the walk provider collaborators once at construction.
    pub(super) const fn new(instruments: I, tree: Tr, syntax: Sy) -> Self {
        Self {
            instruments,
            tree,
            syntax,
        }
    }
}

/// Borrowed per-file tree session lending a live zero-copy YAML syntax tree.
pub(super) struct TreeSessionService<'a, W: SyntaxTreeProviderServicePort, C> {
    /// Reusable worker storage.
    storage: &'a mut W::Storage,
    /// Owning walk provider.
    worker: &'a W,
    /// Engine consumer receiving the tree walk.
    consumer: &'a mut C,
}

impl<'a, W: SyntaxTreeProviderServicePort, C> From<(&'a W, TreeSessionContext<'a, C, W::Storage>)>
    for TreeSessionService<'a, W, C>
{
    fn from((worker, context): (&'a W, TreeSessionContext<'a, C, W::Storage>)) -> Self {
        Self {
            storage: context.storage,
            worker,
            consumer: context.consumer,
        }
    }
}

impl<I, Tr, Sy> SyntaxTreeProviderServicePort for WalkUseCaseImpl<I, Tr, Sy>
where
    I: Instruments,
    Tr: SyntaxTreeOutboundPort,
    Sy: SyntaxServicePort + Send + Sync + 'static,
{
    type Storage = Tr::Storage;

    fn storage(&self) -> Self::Storage {
        self.tree.storage()
    }

    fn grammar(&self) -> WalkVocabulary {
        self.instruments.measure(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(WalkUseCaseImpl.grammar)
            )
            .into(),
            || self.syntax.vocabulary(),
        )
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.tree.capabilities()
    }

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(self.tree.provider_identity())
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = TreeSessionService<'a, Self, C>
    where
        Self: 'a;
}

impl<I, Tr, Sy, C> SyntaxTreeSessionServicePort
    for TreeSessionService<'_, WalkUseCaseImpl<I, Tr, Sy>, C>
where
    I: Instruments,
    Tr: SyntaxTreeOutboundPort,
    Sy: SyntaxServicePort + Send + Sync + 'static,
    C: TreeConsumerServicePort,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        Tr::Session::from((
            &self.worker.tree,
            YamlSessionState {
                consumer: &mut *self.consumer,
                storage: &mut *self.storage,
            },
        ))
        .open_tree(file, source)
    }
}

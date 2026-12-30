//! Canonical Rust `SyntaxTreeProviderServicePort` service.

use crate::domain::syntax::interface::SyntaxServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::outbound::syntax_tree::types::RustSessionState;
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

/// Canonical Rust provider delegating native syntax-tree access to `T`.
#[derive(Clone, Debug)]
pub(super) struct WalkUseCaseImpl<I, S, T> {
    /// Measuring kit injected at provider construction.
    instruments: I,
    /// Syntax vocabulary service publishing kinds, fields, and grammar closures.
    syntax: S,
    /// Zero-shadow-tree native syntax-tree adapter.
    syntax_tree: T,
}

impl<I: Instruments, S, T> WalkUseCaseImpl<I, S, T> {
    /// Bind the instruments, syntax vocabulary service, and native syntax-tree adapter.
    pub(super) const fn new(instruments: I, syntax: S, syntax_tree: T) -> Self {
        Self {
            instruments,
            syntax,
            syntax_tree,
        }
    }
}

impl<I, S, T> SyntaxTreeProviderServicePort for WalkUseCaseImpl<I, S, T>
where
    I: Instruments,
    S: SyntaxServicePort<Instruments = I> + Send + Sync + 'static,
    T: SyntaxTreeOutboundPort,
{
    type Storage = T::Storage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = TreeSessionService<'a, Self, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        self.syntax_tree.storage()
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
        self.syntax_tree.capabilities()
    }

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(self.syntax_tree.provider_identity())
    }
}

/// Bound tree session forwarding directly to `SyntaxTreeOutboundPort`.
pub(super) struct TreeSessionService<'a, W, C>
where
    W: SyntaxTreeProviderServicePort,
    C: TreeConsumerServicePort,
{
    /// Owning provider holding the syntax-tree adapter.
    provider: &'a W,
    /// Downstream engine consumer receiving the native tree.
    consumer: &'a mut C,
    /// Worker-local reusable parse scratch.
    storage: &'a mut W::Storage,
}

impl<'a, W, C> From<(&'a W, TreeSessionContext<'a, C, W::Storage>)> for TreeSessionService<'a, W, C>
where
    W: SyntaxTreeProviderServicePort,
    C: TreeConsumerServicePort,
{
    fn from((provider, context): (&'a W, TreeSessionContext<'a, C, W::Storage>)) -> Self {
        Self {
            provider,
            consumer: context.consumer,
            storage: context.storage,
        }
    }
}

impl<I, S, T, C> SyntaxTreeSessionServicePort
    for TreeSessionService<'_, WalkUseCaseImpl<I, S, T>, C>
where
    I: Instruments,
    S: SyntaxServicePort<Instruments = I> + Send + Sync + 'static,
    T: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        T::Session::from((
            &self.provider.syntax_tree,
            RustSessionState {
                consumer: &mut *self.consumer,
                storage: &mut *self.storage,
            },
        ))
        .open_tree(file, source)
    }
}

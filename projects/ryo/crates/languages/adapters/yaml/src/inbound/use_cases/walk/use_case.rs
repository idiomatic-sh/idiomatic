//! Zero-shadow-tree YAML provider implementing `SyntaxTreeProviderServicePort` and `PolicyServicePort`.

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
use ryo_language::{Instruments, NameText, SuppressionKind, SyntaxAcceptance};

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

impl<'a, W: SyntaxTreeProviderServicePort, C> From<(&'a W, &'a mut C, &'a mut W::Storage)>
    for TreeSessionService<'a, W, C>
{
    fn from((worker, consumer, storage): (&'a W, &'a mut C, &'a mut W::Storage)) -> Self {
        Self {
            storage,
            worker,
            consumer,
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

    fn provider_identity(&self) -> String {
        self.tree.provider_identity()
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
        Tr::Session::from((&self.worker.tree, &mut *self.consumer, &mut *self.storage))
            .open_tree(file, source)
    }
}

/// Comment suppression policies belong to packs; YAML has no attribute-based suppression.
impl<I, Tr, Sy> PolicyServicePort for WalkUseCaseImpl<I, Tr, Sy> {
    type Facts = ();

    fn prepare(
        &self,
        source: ByteSlice<'_>,
        annotations: &[ScopedAnnotation],
        (): &mut Self::Facts,
    ) {
        debug_assert!(
            annotations
                .iter()
                .all(|item| usize::try_from(u32::from(item.owner.end))
                    .is_ok_and(|end| end <= <&[u8]>::from(source).len())),
            "annotation outside the source"
        );
    }

    fn decide(&self, (): &Self::Facts, request: SuppressionRequest<'_>) -> Disposition {
        match request.kind {
            SuppressionKind::Attributes => Disposition::Publish,
        }
    }
}

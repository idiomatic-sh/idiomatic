//! Canonical Rust `SyntaxTreeProviderServicePort` and `PolicyServicePort` service.

use crate::domain::syntax::constants::WARNINGS;
use crate::domain::syntax::interface::SyntaxServicePort;
use crate::domain::syntax::types::{Directive, Level};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use rustc_hash::{FxBuildHasher, FxHashSet};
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

/// Whether directive resolution targets a specific lint list or the aggregate `warnings` group.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DirectiveTarget {
    /// Specific lint names listed on the suppression request.
    Specific,
    /// Aggregate `warnings` lint group.
    Warnings,
}

/// Canonical Rust provider delegating native syntax-tree access and attribute directives to `T`.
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

    fn provider_identity(&self) -> String {
        self.syntax_tree.provider_identity()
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

impl<'a, W, C> From<(&'a W, &'a mut C, &'a mut W::Storage)> for TreeSessionService<'a, W, C>
where
    W: SyntaxTreeProviderServicePort,
    C: TreeConsumerServicePort,
{
    fn from((provider, consumer, storage): (&'a W, &'a mut C, &'a mut W::Storage)) -> Self {
        Self {
            provider,
            consumer,
            storage,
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
            &mut *self.consumer,
            &mut *self.storage,
        ))
        .open_tree(file, source)
    }
}

impl<I, S, T> PolicyServicePort for WalkUseCaseImpl<I, S, T>
where
    I: Send + Sync + 'static,
    S: Send + Sync + 'static,
    T: SyntaxTreeOutboundPort,
{
    type Facts = Vec<Directive>;

    fn prepare(
        &self,
        source: ByteSlice<'_>,
        annotations: &[ScopedAnnotation],
        facts: &mut Self::Facts,
    ) {
        self.syntax_tree.directives(source, annotations, facts);
    }

    fn decide(&self, facts: &Self::Facts, request: SuppressionRequest<'_>) -> Disposition {
        let SuppressionKind::Attributes = request.kind;
        let mut specific_names = FxHashSet::with_hasher(FxBuildHasher);
        specific_names.extend(<&str>::from(request.argument).split(',').map(str::trim));
        decide_with_names(facts, request, &specific_names)
    }
}

/// Resolve the innermost applicable directive using a pre-indexed lint-name set.
fn decide_with_names(
    facts: &[Directive],
    request: SuppressionRequest<'_>,
    specific_names: &FxHashSet<&str>,
) -> Disposition {
    let nearest = |target: DirectiveTarget| {
        facts
            .iter()
            .rev()
            .filter(|fact| {
                fact.span.start <= request.span.start
                    && fact.span.end >= request.span.end
                    && match target {
                        DirectiveTarget::Warnings => fact.name.0 == WARNINGS,
                        DirectiveTarget::Specific => specific_names.contains(fact.name.0.as_str()),
                    }
            })
            .min_by_key(|fact| u32::from(fact.span.end) - u32::from(fact.span.start))
    };
    match nearest(DirectiveTarget::Specific).map_or(Level::Warn, |fact| fact.effect) {
        Level::Silent => Disposition::Suppress,
        Level::Warn
            if nearest(DirectiveTarget::Warnings)
                .is_some_and(|fact| fact.effect == Level::Silent) =>
        {
            Disposition::Suppress
        }
        Level::Warn | Level::Error => Disposition::Publish,
    }
}

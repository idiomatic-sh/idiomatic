//! Public SDK composition root wiring caller-selected providers, loaders, sinks, and `Off` instrumentation.

use crate::resources::query::run::composition as run_composition;
use crate::resources::query::run::errors::RunError;
use crate::resources::query::run::interface::{
    FileLoaderServicePort, QuerySinkServicePort, RunEntryServicePort,
};
use crate::resources::query::run::types::{
    BatchCache, BatchPath, ByteOffset, CacheDisposition, DiagnosticSpan, ExecutionWorkers,
    FileDelivery, FileIndex, HitIdentity, LoadedSourceFile, MatchHit, NodeKindCode,
    ProviderDescriptor, ProviderRegistry, RuleIndex, ScreeningPolicy, SdkByteCount,
    SdkDispatchCount, SdkDurationNanos, SdkHitChunk, SdkHitCount, SdkNodeCount, SdkSettings,
};
use instrumentation::{Instruments, Off};
use ryo_engine::inbound::use_cases::query::errors::QueryError;
use ryo_engine::inbound::use_cases::query::interface::{
    FileLoaderServicePort as CoreFileLoaderServicePort,
    QuerySinkServicePort as CoreQuerySinkServicePort,
};
use ryo_engine::inbound::use_cases::query::types::{
    AdapterIdentifier, BatchBytes as CoreBatchBytes, BatchCache as CoreBatchCache,
    BatchPath as CoreBatchPath, CacheDisposition as CoreCacheDisposition,
    ExecutionWorkers as CoreExecutionWorkers, FileContextMeta as CoreFileContextMeta,
    FileDelivery as CoreFileDelivery, FileHitChunk as CoreFileHitChunk, FileIndex as CoreFileIndex,
    FileModulePath, LoadedSourceFile as CoreLoadedSourceFile, ModuleName, ModuleSourceText,
    QueryModuleSource, QuerySettings, ScreeningPolicy as CoreScreeningPolicy,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_operators::direct_match::schema::DirectHit;
use std::collections::BTreeSet;

/// Composition-root service adapting a caller's [`FileLoaderServicePort`] onto `ryo_engine`.
struct SdkLoaderService<L> {
    /// Caller-supplied on-demand streaming file loader.
    loader: L,
}

impl<L: FileLoaderServicePort> CoreFileLoaderServicePort for SdkLoaderService<L> {
    fn load_file(
        &self,
        index: CoreFileIndex,
        path: &CoreBatchPath,
    ) -> Result<CoreLoadedSourceFile, QueryError> {
        let sdk_path = BatchPath(path.0.clone());
        match self.loader.load_file(FileIndex(index.0), &sdk_path) {
            Ok(loaded) => Ok(CoreLoadedSourceFile {
                source: CoreBatchBytes(loaded.loaded_source.0),
                meta: CoreFileContextMeta {
                    executable: loaded.loaded_meta.executable,
                    readable: loaded.loaded_meta.readable,
                    module: FileModulePath(loaded.loaded_meta.module.0),
                },
            }),
            Err(_) => Err(QueryError::LoaderFailed),
        }
    }
}

impl<L: FileLoaderServicePort> FileLoaderServicePort for SdkLoaderService<L> {
    fn load_file(&self, index: FileIndex, path: &BatchPath) -> Result<LoadedSourceFile, RunError> {
        self.loader.load_file(index, path)
    }
}

/// Composition-root service adapting a caller's [`QuerySinkServicePort`] onto `ryo_engine`.
struct SdkSinkService<S> {
    /// Caller-supplied streaming per-file findings sink.
    sink: S,
}

/// Convert one core `DirectHit` into an SDK `MatchHit`.
const fn map_direct_hit(hit: DirectHit) -> MatchHit {
    MatchHit {
        rule: RuleIndex(hit.rule.0),
        id: HitIdentity {
            anchor_start: ByteOffset(hit.id.start.0),
            anchor_end: ByteOffset(hit.id.end.0),
            anchor_kind: NodeKindCode(hit.id.kind.0),
        },
        start: ByteOffset(hit.start.0),
        end: ByteOffset(hit.end.0),
    }
}

impl<S: QuerySinkServicePort> CoreQuerySinkServicePort for SdkSinkService<S> {
    fn on_file_chunk(
        &self,
        file_index: CoreFileIndex,
        hits: CoreFileHitChunk<'_>,
    ) -> Result<(), QueryError> {
        let sdk_hits: Vec<MatchHit> = hits.0.iter().copied().map(map_direct_hit).collect();
        self.sink
            .on_file_chunk(FileIndex(file_index.0), SdkHitChunk(&sdk_hits))
            .map_err(|_| QueryError::SinkFailed)
    }

    fn on_file(&self, delivery: CoreFileDelivery) -> Result<(), QueryError> {
        let sdk_delivery = FileDelivery {
            delivery_index: FileIndex(delivery.file_index.0),
            delivery_path: BatchPath(delivery.path.0),
            acceptance: delivery.acceptance,
            delivery_hits: delivery.hits.into_iter().map(map_direct_hit).collect(),
            delivery_diagnostics: delivery
                .diagnostics
                .into_iter()
                .map(|span| DiagnosticSpan {
                    span_start: ByteOffset(u32::from(span.start)),
                    span_end: ByteOffset(u32::from(span.end)),
                })
                .collect(),
            cache_disposition: match delivery.cache_disposition {
                CoreCacheDisposition::Live => CacheDisposition::Live,
                CoreCacheDisposition::Replayed => CacheDisposition::Replayed,
            },
            source_bytes: SdkByteCount(delivery.source_bytes.0),
            wall_ns: SdkDurationNanos(delivery.wall_ns.0),
            delivery_nodes: SdkNodeCount(delivery.nodes_visited.0),
            delivery_dispatches: SdkDispatchCount(delivery.anchor_dispatches.0),
            delivery_structural_hits: SdkHitCount(delivery.structural_hits.0),
        };
        self.sink
            .on_file(sdk_delivery)
            .map_err(|_| QueryError::SinkFailed)
    }
}

impl<S: QuerySinkServicePort> QuerySinkServicePort for SdkSinkService<S> {
    fn on_file_chunk(&self, file_index: FileIndex, hits: SdkHitChunk<'_>) -> Result<(), RunError> {
        self.sink.on_file_chunk(file_index, hits)
    }

    fn on_file(&self, delivery: FileDelivery) -> Result<(), RunError> {
        self.sink.on_file(delivery)
    }
}

impl SdkSettings {
    /// Construct the canonical SDK query entry wired to `self`, `provider`, `loader`, `sink`, and `instruments`.
    #[must_use = "use the SDK entry to compile and execute single-file, streaming, and multi-file queries"]
    pub fn bind_instrumented<'a, P, L, S, I>(
        self,
        provider: &'a P,
        loader: L,
        sink: S,
        instruments: I,
    ) -> impl RunEntryServicePort + 'a
    where
        P: SyntaxTreeProviderServicePort + Send + Sync,
        L: FileLoaderServicePort + 'a,
        S: QuerySinkServicePort + 'a,
        I: Instruments + 'a,
    {
        let core_settings = QuerySettings {
            adapter_id: AdapterIdentifier(self.provider_name.0),
            workers: match self.workers {
                ExecutionWorkers::Single => CoreExecutionWorkers::Single,
                ExecutionWorkers::Parallel(count) => CoreExecutionWorkers::Parallel(count),
            },
            cache: match self.cache {
                BatchCache::Off => CoreBatchCache::Off,
                BatchCache::Directory(dir) => CoreBatchCache::Directory(dir),
            },
            screening: match self.screening {
                ScreeningPolicy::Screened => CoreScreeningPolicy::Screened,
                ScreeningPolicy::Diagnosed => CoreScreeningPolicy::Diagnosed,
            },
            modules: self
                .modules
                .into_iter()
                .map(|module| QueryModuleSource {
                    name: ModuleName(module.module_name.0),
                    source: ModuleSourceText(module.module_source.0),
                })
                .collect(),
        };
        let workflow = ryo_engine::factory::new(
            core_settings,
            provider,
            SdkLoaderService { loader },
            SdkSinkService { sink },
            instruments.clone(),
        );
        run_composition::build(workflow, instruments)
    }
}

/// Construct the canonical SDK query entry wired to `settings`, `provider`, `loader`, and `sink`.
#[must_use = "use the SDK entry to compile and execute single-file, streaming, and multi-file queries"]
pub fn new<'a, P, L, S>(
    settings: SdkSettings,
    provider: &'a P,
    loader: L,
    sink: S,
) -> impl RunEntryServicePort + 'a
where
    P: SyntaxTreeProviderServicePort + Send + Sync,
    L: FileLoaderServicePort + 'a,
    S: QuerySinkServicePort + 'a,
{
    settings.bind_instrumented(provider, loader, sink, Off)
}

/// Borrowed provider name key used for duplicate checks without cloning inside loops.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct ProviderNameRef<'a>(&'a str);

/// Validate and append caller-built provider descriptors onto `registry` in O(N log N).
fn append_connections(
    mut registry: ProviderRegistry,
    incoming: Vec<ProviderDescriptor>,
) -> Result<ProviderRegistry, RunError> {
    let mut seen: BTreeSet<ProviderNameRef<'_>> = registry
        .providers
        .iter()
        .map(|existing| ProviderNameRef(existing.name.0.as_str()))
        .collect();
    for descriptor in &incoming {
        let name = descriptor.name.0.as_str();
        if name.trim().is_empty() || !seen.insert(ProviderNameRef(name)) {
            return Err(RunError::InvalidSpec);
        }
    }
    drop(seen);
    registry.providers.extend(incoming);
    Ok(registry)
}

impl ProviderRegistry {
    /// Create an empty language provider registry.
    #[must_use = "register providers into the registry"]
    pub const fn empty() -> Self {
        Self {
            providers: Vec::new(),
        }
    }

    /// Register one caller-selected language provider descriptor, rejecting blank or duplicate names.
    ///
    /// # Errors
    /// Returns [`RunError::InvalidSpec`] when `provider.name` is blank or already registered.
    pub fn with_provider(self, provider: ProviderDescriptor) -> Result<Self, RunError> {
        append_connections(self, vec![provider])
    }

    /// Register a batch of caller-built language provider connections once, rejecting blank or duplicate names.
    ///
    /// # Errors
    /// Propagates any error returned by `make`, or returns [`RunError::InvalidSpec`] on blank or duplicate names.
    pub fn with_connections<B>(self, make: B) -> Result<Self, RunError>
    where
        B: FnOnce() -> Result<Vec<ProviderDescriptor>, RunError>,
    {
        let batch = make()?;
        append_connections(self, batch)
    }
}

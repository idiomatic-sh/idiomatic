//! Public composition root wiring caller-selected language providers into the unified query client.

use crate::internal::query::query::composition as query_composition;
use crate::public::query::client::{Client, LanguageSet};
#[cfg(feature = "instrumentation")]
use crate::public::query::types::Instrumented;
use crate::public::query::types::{Cache, Settings};
use instrumentation::{Instruments, Off};
use ryo_engine::inbound::use_cases::query::errors::QueryError as CoreQueryError;
use ryo_engine::inbound::use_cases::query::interface::{
    LanguageSetServicePort, LanguageWorkersServicePort, StreamTransportServicePort,
};
use ryo_engine::inbound::use_cases::query::types::{
    BatchCache as CoreBatchCache, ExecutionWorkers as CoreExecutionWorkers, LanguageEvalInput,
    LanguageEvalOutput, LanguageEvalPlan, LanguageIndex, LanguageSpec, LanguageSpecs,
    RuntimeSettings, ScreeningPolicy as CoreScreeningPolicy, StreamTransportAction,
    StreamTransportReply,
};
use ryo_language::LanguageName;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_operators::direct_match::concepts::{
    decision_dag, evaluator, flow_reachability, matcher, screener, token_roots,
};
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::walk_runner;
use ryo_plan::select::concepts::lower as select_lower;
use ryo_plan::select::factory as select_factory;
use std::ops::Deref;
use std::sync::Arc;

/// Build a statically monomorphized `DirectMatchServicePort` wired to one language provider and `instruments`.
fn open_direct_match<P, I>(provider: P, instruments: I) -> impl DirectMatchServicePort
where
    P: Deref + Send + Sync,
    P::Target: SyntaxTreeProviderServicePort + Send + Sync,
    I: Instruments + Send + Sync,
{
    let eval = || {
        evaluator::factory::new(
            flow_reachability::factory::new(instruments.clone()),
            instruments.clone(),
        )
    };
    let pass = walk_runner::concepts::walk_pass::factory::new(
        screener::factory::new(eval(), instruments.clone()),
        token_roots::factory::new(instruments.clone()),
        instruments.clone(),
    );
    let runner = walk_runner::factory::new(
        pass,
        matcher::factory::new(instruments.clone()),
        decision_dag::factory::new(instruments.clone()),
        eval(),
        instruments.clone(),
    );
    ryo_operators::factory::new(provider, runner, instruments)
}

/// Extract static vocabulary and capability metadata for one language provider.
fn spec_of<P: SyntaxTreeProviderServicePort>(provider: &P) -> LanguageSpec {
    let id = provider.provider_identity();
    let name =
        id.0.split(':')
            .next()
            .map_or_else(String::new, String::from);
    LanguageSpec {
        name: LanguageName::from(name),
        provider_identity: id,
        vocab: provider.grammar(),
        capabilities: provider.capabilities(),
    }
}

/// Batch-only transport adapter bound by the SDK (`query_stream` is unavailable at compile time).
struct BatchOnlyTransportService;

impl StreamTransportServicePort for BatchOnlyTransportService {
    fn dispatch(
        &self,
        action: StreamTransportAction<'_>,
    ) -> Result<StreamTransportReply, CoreQueryError> {
        match action {
            StreamTransportAction::LoadFile { .. } => Err(CoreQueryError::LoaderFailed),
            StreamTransportAction::DeliverChunk { .. } | StreamTransportAction::DeliverFile(_) => {
                Err(CoreQueryError::SinkFailed)
            }
        }
    }
}

/// Worker dispatch wrapper for a single monomorphized language provider.
struct SingleLanguageWorkersService<DM>(DM);

impl<DM: DirectMatchServicePort> LanguageWorkersServicePort for SingleLanguageWorkersService<DM> {
    fn eval_language(&mut self, i: LanguageEvalInput<'_>) -> Result<LanguageEvalOutput, WalkError> {
        match i.plan {
            LanguageEvalPlan::Screened => self
                .0
                .execute_and_extract(i.program, i.extract, i.file, i.source),
            LanguageEvalPlan::Diagnosed => self
                .0
                .execute_and_extract_diagnosed(i.program, i.extract, i.file, i.source),
            LanguageEvalPlan::ScreenedProfiled(p) => self
                .0
                .execute_and_extract_profiled(i.program, i.extract, i.file, i.source, p),
            LanguageEvalPlan::DiagnosedProfiled(p) => self
                .0
                .execute_and_extract_diagnosed_profiled(i.program, i.extract, i.file, i.source, p),
        }
        .map(LanguageEvalOutput)
    }
}

/// Recursive heterogeneous worker pair dispatching by language slot index.
struct PairLanguageWorkersService<L, R>(L, R);

impl<L: LanguageWorkersServicePort, R: LanguageWorkersServicePort> LanguageWorkersServicePort
    for PairLanguageWorkersService<L, R>
{
    fn eval_language(
        &mut self,
        mut i: LanguageEvalInput<'_>,
    ) -> Result<LanguageEvalOutput, WalkError> {
        if i.lang.0 == 0_usize {
            self.0.eval_language(i)
        } else {
            i.lang = LanguageIndex(i.lang.0.saturating_sub(1_usize));
            self.1.eval_language(i)
        }
    }
}

/// Homogeneous runtime slice worker table dispatching by language slot index.
struct SliceLanguageWorkersService<DM>(Vec<SingleLanguageWorkersService<DM>>);

impl<DM: DirectMatchServicePort> LanguageWorkersServicePort for SliceLanguageWorkersService<DM> {
    fn eval_language(&mut self, i: LanguageEvalInput<'_>) -> Result<LanguageEvalOutput, WalkError> {
        match self.0.get_mut(i.lang.0) {
            Some(worker) => worker.eval_language(i),
            None => Err(WalkError::Library),
        }
    }
}

/// Single-provider `LanguageSetServicePort` with bound instrumentation kit.
struct SingleLanguageSetService<'a, P, I> {
    /// Registered syntax-tree provider reference.
    provider: &'a P,
    /// Instrumentation kit bound at construction.
    instruments: I,
}

impl<'a, P, I> From<(&'a P, I)> for SingleLanguageSetService<'a, P, I> {
    fn from((provider, instruments): (&'a P, I)) -> Self {
        Self {
            provider,
            instruments,
        }
    }
}

impl<'a, P: SyntaxTreeProviderServicePort + Send + Sync, I: Instruments + Send + Sync>
    LanguageSetServicePort for SingleLanguageSetService<'a, P, I>
{
    fn collect_specs(&self) -> LanguageSpecs {
        LanguageSpecs(vec![spec_of(self.provider)])
    }

    fn open_primary(&self) -> Result<impl DirectMatchServicePort + use<'a, P, I>, WalkError> {
        Ok(open_direct_match(self.provider, self.instruments.clone()))
    }

    fn open_workers(&self) -> impl LanguageWorkersServicePort + use<'a, P, I> {
        SingleLanguageWorkersService(open_direct_match(self.provider, self.instruments.clone()))
    }
}

/// Recursive heterogeneous `LanguageSetServicePort` pairing a head provider and remaining group.
struct PairLanguageSetService<L, R> {
    /// Head provider service.
    head: L,
    /// Remaining tail provider set service.
    tail: R,
}

impl<L: LanguageSetServicePort, R: LanguageSetServicePort> LanguageSetServicePort
    for PairLanguageSetService<L, R>
{
    fn collect_specs(&self) -> LanguageSpecs {
        let mut specs = self.head.collect_specs().0;
        specs.extend(self.tail.collect_specs().0);
        LanguageSpecs(specs)
    }

    fn open_primary(&self) -> Result<impl DirectMatchServicePort + use<L, R>, WalkError> {
        self.head.open_primary()
    }

    fn open_workers(&self) -> impl LanguageWorkersServicePort + use<L, R> {
        PairLanguageWorkersService(self.head.open_workers(), self.tail.open_workers())
    }
}

/// Homogeneous borrowed slice `LanguageSetServicePort` with bound instrumentation kit.
struct SliceLanguageSetService<'a, P, I> {
    /// Borrowed provider slice.
    providers: &'a [P],
    /// Instrumentation kit bound at construction.
    instruments: I,
}

impl<'a, P, I> From<(&'a [P], I)> for SliceLanguageSetService<'a, P, I> {
    fn from((providers, instruments): (&'a [P], I)) -> Self {
        Self {
            providers,
            instruments,
        }
    }
}

impl<'a, P: SyntaxTreeProviderServicePort + Send + Sync, I: Instruments + Send + Sync>
    LanguageSetServicePort for SliceLanguageSetService<'a, P, I>
{
    fn collect_specs(&self) -> LanguageSpecs {
        LanguageSpecs(self.providers.iter().map(spec_of).collect())
    }

    fn open_primary(&self) -> Result<impl DirectMatchServicePort + use<'a, P, I>, WalkError> {
        match self.providers.first() {
            Some(provider) => Ok(open_direct_match(provider, self.instruments.clone())),
            None => Err(WalkError::Library),
        }
    }

    fn open_workers(&self) -> impl LanguageWorkersServicePort + use<'a, P, I> {
        SliceLanguageWorkersService(
            self.providers
                .iter()
                .map(|p| {
                    SingleLanguageWorkersService(open_direct_match(p, self.instruments.clone()))
                })
                .collect(),
        )
    }
}

/// Homogeneous owned reference vector `LanguageSetServicePort` with bound instrumentation kit.
struct VecLanguageSetService<'a, P, I> {
    /// Borrowed provider references.
    providers: Vec<&'a P>,
    /// Instrumentation kit bound at construction.
    instruments: I,
}

impl<'a, P, I> From<(Vec<&'a P>, I)> for VecLanguageSetService<'a, P, I> {
    fn from((providers, instruments): (Vec<&'a P>, I)) -> Self {
        Self {
            providers,
            instruments,
        }
    }
}

impl<'a, P: SyntaxTreeProviderServicePort + Send + Sync, I: Instruments + Send + Sync>
    LanguageSetServicePort for VecLanguageSetService<'a, P, I>
{
    fn collect_specs(&self) -> LanguageSpecs {
        LanguageSpecs(self.providers.iter().copied().map(spec_of).collect())
    }

    fn open_primary(&self) -> Result<impl DirectMatchServicePort + use<'a, P, I>, WalkError> {
        match self.providers.first().copied() {
            Some(provider) => Ok(open_direct_match(provider, self.instruments.clone())),
            None => Err(WalkError::Library),
        }
    }

    fn open_workers(&self) -> impl LanguageWorkersServicePort + use<'a, P, I> {
        SliceLanguageWorkersService(
            self.providers
                .iter()
                .copied()
                .map(|p| {
                    SingleLanguageWorkersService(open_direct_match(p, self.instruments.clone()))
                })
                .collect(),
        )
    }
}

/// Owned shared single-provider `LanguageSetServicePort` with bound instrumentation kit.
struct ArcLanguageSetService<P, I> {
    /// Shared syntax-tree provider handle.
    provider: Arc<P>,
    /// Instrumentation kit bound at construction.
    instruments: I,
}

impl<P, I> From<(Arc<P>, I)> for ArcLanguageSetService<P, I> {
    fn from((provider, instruments): (Arc<P>, I)) -> Self {
        Self {
            provider,
            instruments,
        }
    }
}

impl<P: SyntaxTreeProviderServicePort + Send + Sync, I: Instruments + Send + Sync>
    LanguageSetServicePort for ArcLanguageSetService<P, I>
{
    fn collect_specs(&self) -> LanguageSpecs {
        LanguageSpecs(vec![spec_of(self.provider.as_ref())])
    }

    fn open_primary(&self) -> Result<impl DirectMatchServicePort + use<P, I>, WalkError> {
        Ok(open_direct_match(
            Arc::clone(&self.provider),
            self.instruments.clone(),
        ))
    }

    fn open_workers(&self) -> impl LanguageWorkersServicePort + use<P, I> {
        SingleLanguageWorkersService(open_direct_match(
            Arc::clone(&self.provider),
            self.instruments.clone(),
        ))
    }
}

/// Homogeneous owned shared-provider vector `LanguageSetServicePort` with bound instrumentation kit.
struct ArcVecLanguageSetService<P, I> {
    /// Shared syntax-tree provider handles.
    providers: Vec<Arc<P>>,
    /// Instrumentation kit bound at construction.
    instruments: I,
}

impl<P, I> From<(Vec<Arc<P>>, I)> for ArcVecLanguageSetService<P, I> {
    fn from((providers, instruments): (Vec<Arc<P>>, I)) -> Self {
        Self {
            providers,
            instruments,
        }
    }
}

impl<P: SyntaxTreeProviderServicePort + Send + Sync, I: Instruments + Send + Sync>
    LanguageSetServicePort for ArcVecLanguageSetService<P, I>
{
    fn collect_specs(&self) -> LanguageSpecs {
        LanguageSpecs(
            self.providers
                .iter()
                .map(|provider| spec_of(provider.as_ref()))
                .collect(),
        )
    }

    fn open_primary(&self) -> Result<impl DirectMatchServicePort + use<P, I>, WalkError> {
        match self.providers.first() {
            Some(provider) => Ok(open_direct_match(
                Arc::clone(provider),
                self.instruments.clone(),
            )),
            None => Err(WalkError::Library),
        }
    }

    fn open_workers(&self) -> impl LanguageWorkersServicePort + use<P, I> {
        SliceLanguageWorkersService(
            self.providers
                .iter()
                .map(|provider| {
                    SingleLanguageWorkersService(open_direct_match(
                        Arc::clone(provider),
                        self.instruments.clone(),
                    ))
                })
                .collect(),
        )
    }
}

/// Passive type-level mapping from a caller's provider input to its instrumented engine service.
trait ProviderInput: Sized + Send + Sync {
    /// Concrete `LanguageSetServicePort` adapter constructed via `From<(Self, I)>`.
    type Bound<I: Instruments + Send + Sync>: LanguageSetServicePort + From<(Self, I)>;
}

impl<'a, P: SyntaxTreeProviderServicePort + Send + Sync> ProviderInput for &'a P {
    type Bound<I: Instruments + Send + Sync> = SingleLanguageSetService<'a, P, I>;
}

impl<'a, P, R, I> From<((&'a P, R), I)>
    for PairLanguageSetService<SingleLanguageSetService<'a, P, I>, R::Bound<I>>
where
    P: SyntaxTreeProviderServicePort + Send + Sync,
    R: ProviderInput,
    I: Instruments + Send + Sync,
{
    fn from(((head, tail), instruments): ((&'a P, R), I)) -> Self {
        Self {
            head: SingleLanguageSetService::from((head, instruments.clone())),
            tail: R::Bound::from((tail, instruments)),
        }
    }
}

impl<'a, P: SyntaxTreeProviderServicePort + Send + Sync, R: ProviderInput> ProviderInput
    for (&'a P, R)
{
    type Bound<I: Instruments + Send + Sync> =
        PairLanguageSetService<SingleLanguageSetService<'a, P, I>, R::Bound<I>>;
}

impl<'a, P: SyntaxTreeProviderServicePort + Send + Sync> ProviderInput for &'a [P] {
    type Bound<I: Instruments + Send + Sync> = SliceLanguageSetService<'a, P, I>;
}

impl<'a, P: SyntaxTreeProviderServicePort + Send + Sync> ProviderInput for Vec<&'a P> {
    type Bound<I: Instruments + Send + Sync> = VecLanguageSetService<'a, P, I>;
}

impl<P: SyntaxTreeProviderServicePort + Send + Sync> ProviderInput for Arc<P> {
    type Bound<I: Instruments + Send + Sync> = ArcLanguageSetService<P, I>;
}

impl<P, R, I> From<((Arc<P>, R), I)>
    for PairLanguageSetService<ArcLanguageSetService<P, I>, R::Bound<I>>
where
    P: SyntaxTreeProviderServicePort + Send + Sync,
    R: ProviderInput,
    I: Instruments + Send + Sync,
{
    fn from(((head, tail), instruments): ((Arc<P>, R), I)) -> Self {
        Self {
            head: ArcLanguageSetService::from((head, instruments.clone())),
            tail: R::Bound::from((tail, instruments)),
        }
    }
}

impl<P: SyntaxTreeProviderServicePort + Send + Sync, R: ProviderInput> ProviderInput
    for (Arc<P>, R)
{
    type Bound<I: Instruments + Send + Sync> =
        PairLanguageSetService<ArcLanguageSetService<P, I>, R::Bound<I>>;
}

impl<P: SyntaxTreeProviderServicePort + Send + Sync> ProviderInput for Vec<Arc<P>> {
    type Bound<I: Instruments + Send + Sync> = ArcVecLanguageSetService<P, I>;
}

/// Compose the engine, select lowerer, and SDK entry service for `languages` and `instruments`.
fn build_with_instruments<'a, L, I>(
    settings: Settings,
    languages: L,
    instruments: I,
) -> impl Client + 'a
where
    L: ProviderInput + 'a,
    I: Instruments + Send + Sync + 'a,
{
    let core_settings = RuntimeSettings {
        workers: if settings.workers.0.get() == 1_usize {
            CoreExecutionWorkers::Single
        } else {
            CoreExecutionWorkers::Parallel(settings.workers.0)
        },
        cache: match settings.cache {
            Cache::Off => CoreBatchCache::Off,
            Cache::Directory(dir) => CoreBatchCache::Directory(dir),
        },
        screening: CoreScreeningPolicy::Screened,
    };
    let engine_languages = L::Bound::from((languages, instruments.clone()));
    let workflow = ryo_engine::factory::new(
        core_settings,
        engine_languages,
        BatchOnlyTransportService,
        instruments.clone(),
    );
    let select_svc = select_factory::new(
        select_lower::factory::new(instruments.clone()),
        instruments.clone(),
    );
    query_composition::build(workflow, select_svc, instruments)
}

impl<P: SyntaxTreeProviderServicePort + Send + Sync> LanguageSet for &P {
    fn build_client<'a>(self, settings: Settings) -> impl Client + 'a
    where
        Self: 'a,
    {
        build_with_instruments(settings, self, Off)
    }
}

impl<P: SyntaxTreeProviderServicePort + Send + Sync, R: ProviderInput> LanguageSet for (&P, R) {
    fn build_client<'a>(self, settings: Settings) -> impl Client + 'a
    where
        Self: 'a,
    {
        build_with_instruments(settings, self, Off)
    }
}

impl<P: SyntaxTreeProviderServicePort + Send + Sync> LanguageSet for &[P] {
    fn build_client<'a>(self, settings: Settings) -> impl Client + 'a
    where
        Self: 'a,
    {
        build_with_instruments(settings, self, Off)
    }
}

impl<P: SyntaxTreeProviderServicePort + Send + Sync> LanguageSet for Vec<&P> {
    fn build_client<'a>(self, settings: Settings) -> impl Client + 'a
    where
        Self: 'a,
    {
        build_with_instruments(settings, self, Off)
    }
}

impl<P: SyntaxTreeProviderServicePort + Send + Sync> LanguageSet for Arc<P> {
    fn build_client<'a>(self, settings: Settings) -> impl Client + 'a
    where
        Self: 'a,
    {
        build_with_instruments(settings, self, Off)
    }
}

impl<P: SyntaxTreeProviderServicePort + Send + Sync, R: ProviderInput> LanguageSet for (Arc<P>, R) {
    fn build_client<'a>(self, settings: Settings) -> impl Client + 'a
    where
        Self: 'a,
    {
        build_with_instruments(settings, self, Off)
    }
}

impl<P: SyntaxTreeProviderServicePort + Send + Sync> LanguageSet for Vec<Arc<P>> {
    fn build_client<'a>(self, settings: Settings) -> impl Client + 'a
    where
        Self: 'a,
    {
        build_with_instruments(settings, self, Off)
    }
}

#[cfg(feature = "instrumentation")]
impl<L: ProviderInput, I: Instruments + Send + Sync> LanguageSet for Instrumented<L, I> {
    fn build_client<'a>(self, settings: Settings) -> impl Client + 'a
    where
        Self: 'a,
    {
        build_with_instruments(settings, self.languages, self.instruments)
    }
}

/// Construct the canonical unified query client wired to `settings` and `languages`.
///
/// Pass a single provider `&provider` or `Arc::new(provider)`,
/// `ryo::languages![&lang_a, &lang_b, ...]` or `ryo::languages![Arc::new(lang_a), Arc::new(lang_b), ...]`
/// for any number of heterogeneous providers, or a homogeneous slice `&providers[..]` / `Vec<&provider>` / `Vec<Arc<provider>>`.
#[must_use = "use the client to compile rules and evaluate single-file and cross-file queries"]
pub fn new<'a, LS>(settings: Settings, languages: LS) -> impl Client + 'a
where
    LS: LanguageSet + 'a,
{
    languages.build_client(settings)
}

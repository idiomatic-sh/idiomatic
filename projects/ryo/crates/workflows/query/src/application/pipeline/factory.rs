//! Bind one query pipeline to the caller's graph and execution policies.

use super::concepts::slot_observer::interface::SlotObserverServicePort;
use super::interface::{BatchServicePort, PipelineServicePort};
use super::service::{BatchBindings, BatchReader, BatchRepository, Execution, PipelineService};
use super::types::{
    CorePipelineParts, Engines, Inventory, Loading, PipelineAdmission, PipelineAnswers,
    PipelineDomain, PipelineRouting, Planning, Reporting, RuleSelection, ScopeKeys, SelectedCache,
    SelectedCorpus, SelectedRefusal, SelectedRuntime, SelectedSessionReport, SelectedStorage,
    UnclaimedPolicy,
};
use crate::domain::admit::interface::AdmitServicePort;
use crate::domain::answer_codec::concepts::key_inputs::interface::KeyInputsServicePort;
use crate::domain::answer_codec::interface::AnswerCodecServicePort;
use crate::domain::decode::concepts::batch_decode::interface::BatchDecodeServicePort;
use crate::domain::route::concepts::engine_plan::interface::EnginePlanServicePort;
use crate::domain::route::interface::RouteServicePort;
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::cache::types::{BuildIdentityLookup, CachePersistence, Kept};
use crate::outbound::corpus::interface::CorpusOutboundPort;
use crate::outbound::load::interface::LoadOutboundPort;
use crate::outbound::path_globs::interface::PathGlobsOutboundPort;
use crate::outbound::refusal::interface::RefusalOutboundPort;
use crate::outbound::refusal::types::Refusal;
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use crate::outbound::scheduler::types::SelectedScheduler;
use crate::outbound::session_report::interface::SessionReportOutboundPort;

use core::ops::Deref;
use instrumentation::Instruments;
use ryo_engine::answers::types::RowKeeping;
use ryo_engine::cross_file::interface::CrossFileServicePort;
use ryo_engine::scan::interface::ScanServicePort;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::description::types::HostedRelation;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use std::sync::Arc;

/// Allocate the bounded admission cache once for this session.
#[must_use = "use the bound pipeline to execute a batch"]
pub(crate) fn new<
    Cf,
    Sc,
    Lg,
    Ld,
    DiskCo,
    MemCo,
    Pg,
    DiscCa,
    MemCa,
    FileCa,
    OffSr,
    LineSr,
    NodeSr,
    Rf,
    RfFn,
    SeqSh,
    RaySh,
    I,
    Ad,
    Ac,
    Ki,
    Bd,
    Rt,
    Ep,
    Cat,
    ObsHost,
>(
    core: CorePipelineParts<Engines<Sc, Cf>, RuleSelection<Lg, Loading<Ld, Pg>>>,
    storage: SelectedStorage<
        BoundInventory<DiskCo, MemCo, ObsHost>,
        SelectedCache<DiscCa, MemCa, FileCa>,
    >,
    runtime: BatchRuntime<OffSr, LineSr, NodeSr, Rf, RfFn, SeqSh, RaySh>,
    domain: BatchDomain<Ad, Ac, Ki, Rt, Ep, Cat, Bd>,
    row_keeping: RowKeeping,
    unclaimed_policy: UnclaimedPolicy,
    instruments: I,
) -> impl BatchServicePort + PipelineServicePort<Kit = I>
where
    Cf: CrossFileServicePort<Instruments = I>,
    Sc: ScanServicePort<
            Instruments = I,
            Store = Cf::Store,
            Host = Rt::Host,
            Project = Cf::Population,
        >,
    Lg: LanguagePortServicePort<Instruments = I>,
    Ld: LoadOutboundPort,
    DiskCo: CorpusOutboundPort,
    MemCo: CorpusOutboundPort,
    Pg: PathGlobsOutboundPort,
    DiscCa: CacheOutboundPort,
    MemCa: CacheOutboundPort,
    FileCa: CacheOutboundPort,
    OffSr: SessionReportOutboundPort,
    LineSr: SessionReportOutboundPort,
    NodeSr: SessionReportOutboundPort,
    Rf: RefusalOutboundPort,
    RfFn: Fn(&RyoQlQuery, &[HostedRelation]) -> Refusal + Send + Sync,
    SeqSh: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    RaySh: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    I: Instruments,
    Ad: AdmitServicePort,
    Ac: AnswerCodecServicePort,
    Ki: KeyInputsServicePort,
    Bd: BatchDecodeServicePort<Kit = I>,
    Rt: RouteServicePort,
    Ep: EnginePlanServicePort,
    Cat: CatalogServicePort + Send + Sync,
    ObsHost: SlotObserverServicePort,
{
    BatchReader {
        pipeline: PipelineService::new(row_keeping, unclaimed_policy, instruments).into_session(),
        bindings: BatchBindings {
            execution: Execution { core, domain },
            repository: BatchRepository { storage, runtime },
        },
    }
}
impl<D: CacheOutboundPort, M: CacheOutboundPort, F: CacheOutboundPort> SelectedCache<D, M, F> {
    /// Retention policy of the selected adapter.
    pub(crate) fn persistence(&self) -> CachePersistence {
        match self {
            SelectedCache::Discard(port) => port.persistence(),
            SelectedCache::Memory(port) => port.persistence(),
            SelectedCache::File(port) => port.persistence(),
        }
    }

    /// Read the current snapshot.
    pub(crate) fn read(&self) -> Result<Kept, CacheError> {
        match self {
            SelectedCache::Discard(port) => port.read(),
            SelectedCache::Memory(port) => port.read(),
            SelectedCache::File(port) => port.read(),
        }
    }

    /// Publish the completed scopes.
    pub(crate) fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        match self {
            SelectedCache::Discard(port) => port.keep(updates),
            SelectedCache::Memory(port) => port.keep(updates),
            SelectedCache::File(port) => port.keep(updates),
        }
    }

    /// Identify the executable used for this store.
    pub(crate) fn build_identity(&self) -> Result<BuildIdentityLookup, CacheError> {
        match self {
            SelectedCache::Discard(port) => port.build_identity(),
            SelectedCache::Memory(port) => port.build_identity(),
            SelectedCache::File(port) => port.build_identity(),
        }
    }
}

/// Files and their shared observation host.
type BoundInventory<D, M, O> = Inventory<Arc<SelectedCorpus<D, M>>, O>;
/// Session statistics and refusal reporting.
type SessionReporting<O, L, N, R, F> =
    Reporting<SelectedSessionReport<O, L, N>, SelectedRefusal<R, F>>;
/// Planning and decoding for a batch.
type BatchPlanning<R, E, C, D> = Planning<PipelineRouting<R, E>, PipelineAnswers<C, D>>;

/// Rule admission and key derivation.
type BatchAdmission<A, C, K> = PipelineAdmission<A, ScopeKeys<Arc<C>, K>>;
/// Reporting and selected scheduler.
type BatchRuntime<O, L, N, R, F, S, T> =
    SelectedRuntime<SessionReporting<O, L, N, R, F>, SelectedScheduler<S, T>>;

/// All domain operations selected at composition.
type BatchDomain<A, C, K, R, E, T, D> =
    PipelineDomain<BatchAdmission<A, C, K>, BatchPlanning<R, E, T, D>>;

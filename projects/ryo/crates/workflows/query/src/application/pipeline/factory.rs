//! Bind one query pipeline to the caller's graph and execution policies.

use super::concepts::slot_observer::interface::SlotObserverServicePort;
use super::interface::PipelineServicePort;
use super::service::{BoundPipelineEnv, PipelineService};
use super::types::{
    CorePipelineParts, PipelineDomain, PipelineParts, SelectedRuntime, SelectedStorage,
    UnclaimedPolicy,
};
use crate::domain::admit::interface::AdmitServicePort;
use crate::domain::answer_codec::concepts::key_inputs::interface::KeyInputsServicePort;
use crate::domain::answer_codec::interface::AnswerCodecServicePort;
use crate::domain::decode::concepts::batch_decode::interface::BatchDecodeServicePort;
use crate::domain::route::concepts::engine_plan::interface::EnginePlanServicePort;
use crate::domain::route::interface::RouteServicePort;
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::corpus::interface::CorpusOutboundPort;
use crate::outbound::load::interface::LoadOutboundPort;
use crate::outbound::path_globs::interface::PathGlobsOutboundPort;
use crate::outbound::refusal::interface::RefusalOutboundPort;
use crate::outbound::refusal::types::Refusal;
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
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
    core: CorePipelineParts<Cf, Sc, Lg, Ld, Pg>,
    storage: SelectedStorage<DiskCo, MemCo, DiscCa, MemCa, FileCa, ObsHost>,
    runtime: SelectedRuntime<OffSr, LineSr, NodeSr, Rf, RfFn, SeqSh, RaySh>,
    domain: PipelineDomain<Ad, Arc<Ac>, Ki, Bd, Rt, Ep, Cat>,
    row_keeping: RowKeeping,
    unclaimed_policy: UnclaimedPolicy,
    instruments: I,
) -> impl PipelineServicePort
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
    let parts = PipelineParts {
        scan: core.scan,
        cross_file: core.cross_file,
        language: core.language,
        load: core.load,
        corpus: storage.corpus,
        path_globs: core.path_globs,
        cache: storage.cache,
        session_report: runtime.session_report,
        refusal: runtime.refusal,
        scheduler: runtime.scheduler,
    };
    PipelineService::<
        BoundPipelineEnv<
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
        >,
    >::new(
        parts,
        domain,
        storage.observer_host,
        row_keeping,
        unclaimed_policy,
        instruments,
    )
}

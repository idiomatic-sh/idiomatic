//! Construct query sessions from the caller's dependencies.
use crate::application::pipeline;
use crate::application::pipeline::interface::{
    PipelineDomain, PipelineEnv as ExecutionEnv, PipelineInputs, PipelineServicePort,
};
use crate::application::pipeline::types::UnclaimedPolicy;
use crate::domain::admit::service::AdmissionGroups;
use crate::domain::answer_codec::concepts::key_inputs::service::ProjectHasher;
use crate::domain::answer_codec::service::ScopeHasher;
use crate::domain::decode::concepts::batch_decode::service::SlotDecoder;
use crate::domain::decode::service::RowProjector;
use crate::domain::route::concepts::engine_plan::service::ShardPlanner;
use crate::domain::route::service::OverlayMerger;
use crate::inbound::use_cases::query::interface::{QueryFactoryServicePort, QueryUseCase};
use crate::inbound::use_cases::query::types::{PipelineEnv, PipelineParts};
use crate::inbound::use_cases::rows::interface::RowsUseCase;
use crate::inbound::use_cases::rows::types::{RowsEnv, RowsPorts};
use crate::inbound::use_cases::{query, rows};
use crate::{MemoryBytes, MemoryOutboundPort, QueryHeadingsOutboundPort, SchedulerOutboundPort};
use instrumentation::Instruments;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_engine::{CrossFileSpread, RowKeeping};
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Supply the dependencies for one workflow or pipeline.
///
/// The implementation remains private.
///
/// ```compile_fail,E0603
/// use ryo_query::application::pipeline::service::PipelineService;
/// ```
///
/// ```compile_fail,E0603
/// use ryo_query::factory::Query;
/// ```
#[must_use = "select the operation to construct"]
pub const fn new<T>(inputs: T) -> impl QueryFactoryServicePort<T> {
    Query { inputs }
}

/// Caller-supplied construction inputs for a single operation.
#[derive(Debug)]
struct Query<T> {
    /// The dependencies for this operation.
    inputs: T,
}

impl<Inputs> QueryFactoryServicePort<Inputs> for Query<Inputs> {
    fn pipeline<E>(self) -> impl PipelineServicePort
    where
        E: PipelineEnv,
        Inputs: Into<(PipelineParts<E>, RowKeeping, UnclaimedPolicy)>,
    {
        let (parts, keeping, policy) = self.inputs.into();
        let domain = PipelineDomain {
            groups: AdmissionGroups::new(parts.instruments.clone()),
            overlays: OverlayMerger::new(parts.instruments.clone()),
            shard_planner: ShardPlanner::new(parts.instruments.clone()),
            slot_decoder: SlotDecoder::new(parts.instruments.clone()),
            projects: ProjectHasher::new(parts.instruments.clone()),
            scopes: ScopeHasher::new(parts.instruments.clone()),
        };
        let inputs = PipelineInputs::<PipelineParts<E>> {
            scan: parts.scan,
            cross_file: parts.cross_file,
            language: parts.language,
            load: parts.load,
            corpus: parts.corpus,
            path_globs: parts.path_globs,
            cache: parts.cache,
            session_report: parts.session_report,
            refusal: parts.refusal,
            scheduler: parts.scheduler,
            instruments: parts.instruments,
        };
        pipeline::factory::new(inputs, domain, keeping, policy)
    }

    fn bind_findings<E>(self) -> impl QueryUseCase
    where
        E: PipelineEnv,
        Inputs: Into<PipelineParts<E>>,
    {
        let dependencies: PipelineParts<E> = self.inputs.into();
        let instruments = dependencies.instruments;
        let dependencies = PipelineParts::<E> {
            instruments: instruments.clone(),
            ..dependencies
        };
        let pipeline =
            new((dependencies, RowKeeping::OnePerKey, UnclaimedPolicy::Ignore)).pipeline();
        new((pipeline, instruments)).query()
    }

    fn query<P, I>(self) -> impl QueryUseCase
    where
        P: PipelineServicePort,
        I: Instruments,
        Inputs: Into<(P, I)>,
    {
        let (pipeline, instruments) = self.inputs.into();
        query::factory::new(pipeline, instruments)
    }

    fn bind_rows<E>(self) -> impl RowsUseCase
    where
        E: RowsEnv,
        Inputs: Into<(RowsPorts<E>, E::Instruments)>,
    {
        let (ports, instruments) = self.inputs.into();
        let dependencies = PipelineParts::<RowsPorts<E>> {
            scan: ports.scan,
            cross_file: ports.cross_file,
            language: ports.language,
            load: ports.load,
            corpus: ports.corpus,
            path_globs: ports.path_globs,
            cache: ports.cache,
            session_report: ports.session_report,
            refusal: ports.refusal,
            scheduler: ports.scheduler,
            instruments: instruments.clone(),
        };
        let pipeline =
            new((dependencies, RowKeeping::EveryRow, UnclaimedPolicy::Report)).pipeline();
        new((pipeline, ports.memory, ports.headings, instruments)).rows()
    }

    fn rows<P, M, H, I>(self) -> impl RowsUseCase
    where
        P: PipelineServicePort,
        M: MemoryOutboundPort,
        H: QueryHeadingsOutboundPort,
        I: Instruments,
        Inputs: Into<(P, M, H, I)>,
    {
        let (pipeline, memory, headings, instruments) = self.inputs.into();
        let projector = RowProjector::new(instruments.clone());
        rows::factory::new(pipeline, memory, headings, projector, instruments)
    }

    fn budget<M, I>(self) -> impl RuleBudgetServicePort
    where
        M: MemoryOutboundPort,
        I: Instruments,
        Inputs: Into<(M, MemoryBytes, I)>,
    {
        let (memory, limit, kit) = self.inputs.into();
        crate::application::budget::factory::new(memory, limit, kit)
    }

    fn spread<T, S, I>(self) -> impl CrossFileSpread<T>
    where
        T: WorkerTablesServicePort,
        S: SchedulerOutboundPort,
        I: Instruments,
        Inputs: Into<(S, I)>,
    {
        let (scheduler, instruments) = self.inputs.into();
        crate::application::spread::factory::new(scheduler, instruments)
    }
}

impl<E: RowsEnv> PipelineEnv for RowsPorts<E> {
    type CrossFile = E::CrossFile;
    type Scan = E::Scan;
    type Language = E::Language;
    type Load = E::Load;
    type Corpus = E::Corpus;
    type PathGlobs = E::PathGlobs;
    type Cache = E::Cache;
    type SessionReport = E::SessionReport;
    type Refusal = E::Refusal;
    type Scheduler = E::Scheduler;
    type Instruments = E::Instruments;
}

impl<E: PipelineEnv> ExecutionEnv for PipelineParts<E> {
    type CrossFile = E::CrossFile;
    type Scan = E::Scan;
    type Language = E::Language;
    type Load = E::Load;
    type Corpus = E::Corpus;
    type PathGlobs = E::PathGlobs;
    type Cache = E::Cache;
    type SessionReport = E::SessionReport;
    type Refusal = E::Refusal;
    type Scheduler = E::Scheduler;
    type Instruments = E::Instruments;
}

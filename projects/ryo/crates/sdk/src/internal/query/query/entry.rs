//! `query` entry lowering fluent `Rule` lists and executing batch and pull-stream queries through `QueryUseCase`.

use super::schemas;
use crate::public::query::client::{Client, Program};
use crate::public::query::errors::Error;
use crate::public::query::types::{Files, Report, Rule, RuleId, StreamItem};
use instrumentation::Instruments;
use ryo_engine::inbound::use_cases::query::interface::QueryUseCase;
use ryo_engine::inbound::use_cases::query::types::{
    CompiledPack, ProfileRecording as CoreProfileRecording,
};
use ryo_plan::select::interface::SelectServicePort;
use std::sync::Arc;

/// Owned compiled executable handle sharing a [`QueryUseCase`] and cloned instrumentation recorder.
#[derive(Debug)]
pub(super) struct ProgramHandle<U, I> {
    /// Shared query workflow executing batches and pull streams.
    operation: Arc<U>,
    /// Instrumentation recorder cloned from the originating [`QueryEntryService`].
    instruments: I,
    /// Sealed compiled engine pack.
    pack: CompiledPack,
    /// Ordered rule identifiers stamped onto emitted results.
    rule_ids: Arc<[RuleId]>,
}

impl<U, I> ProgramHandle<U, I>
where
    U: QueryUseCase + Send + Sync,
    I: Instruments,
{
    fn run_batch(&self, files: Files, recording: CoreProfileRecording) -> Result<Report, Error> {
        self.instruments.measure(schemas::query_point(), || {
            let core_request = schemas::read(self.pack.clone(), files, recording)?;
            let report = self
                .operation
                .query(core_request)
                .map_err(schemas::map_query_error)?;
            tracing::debug!(
                files = report.files.len(),
                rejected = report.rejected_files.len(),
                compare_hits = report.compare_hits.len()
            );
            schemas::write_report(report, &self.rule_ids, self.pack.domain.rule_count)
        })
    }

    fn run_stream(
        &self,
        files: Files,
        recording: CoreProfileRecording,
    ) -> Result<impl Iterator<Item = Result<StreamItem, Error>> + '_, Error> {
        let (stream, paths) = self.instruments.measure(schemas::query_point(), || {
            let prepared = schemas::read_stream(self.pack.clone(), files, recording)?;
            let stream = self
                .operation
                .open_stream(prepared.request)
                .map_err(schemas::map_query_error)?;
            Ok((stream, prepared.paths))
        })?;
        let items = schemas::write_stream(
            stream,
            paths,
            Arc::clone(&self.rule_ids),
            self.pack.domain.rule_count,
        );
        Ok(self
            .instruments
            .measure_pulls(schemas::query_point(), items))
    }
}

impl<U, I> Program for ProgramHandle<U, I>
where
    U: QueryUseCase + Send + Sync,
    I: Instruments,
{
    fn query(&self, files: Files) -> Result<Report, Error> {
        self.run_batch(files, CoreProfileRecording::Off)
    }

    fn query_stream(
        &self,
        files: Files,
    ) -> Result<impl Iterator<Item = Result<StreamItem, Error>> + '_, Error> {
        self.run_stream(files, CoreProfileRecording::Off)
    }

    #[cfg(feature = "instrumentation")]
    fn query_profiled(&self, files: Files) -> Result<Report, Error> {
        self.run_batch(files, CoreProfileRecording::On)
    }

    #[cfg(feature = "instrumentation")]
    fn query_stream_profiled(
        &self,
        files: Files,
    ) -> Result<impl Iterator<Item = Result<StreamItem, Error>> + '_, Error> {
        self.run_stream(files, CoreProfileRecording::On)
    }
}

/// Boundary client lowering fluent rules and delegating compilation and execution to `QueryUseCase`.
#[derive(Debug)]
pub(super) struct QueryEntryService<U, SL, I> {
    /// Shared batch query workflow passed into compiled [`ProgramHandle`]s.
    operation: Arc<U>,
    /// Injected fluent selector lowerer.
    select: SL,
    /// Instrumentation recorder bound at the edge and cloned into compiled [`ProgramHandle`]s.
    instruments: I,
}

impl<U, SL, I> QueryEntryService<U, SL, I>
where
    U: QueryUseCase + Send + Sync,
    SL: SelectServicePort,
    I: Instruments,
{
    /// Bind the caller-selected query workflow, selector lowerer, and measurement instruments.
    pub(super) fn new(operation: U, select: SL, instruments: I) -> Self {
        Self {
            operation: Arc::new(operation),
            select,
            instruments,
        }
    }
}

impl<U, SL, I> Client for QueryEntryService<U, SL, I>
where
    U: QueryUseCase + Send + Sync,
    SL: SelectServicePort,
    I: Instruments,
{
    type Program = ProgramHandle<U, I>;

    fn compile(&self, rules: Vec<Rule>) -> Result<Self::Program, Error> {
        self.instruments.measure(schemas::compile_point(), || {
            let checked = schemas::read_rules(rules)?;
            let lowered = checked
                .entries
                .into_iter()
                .map(|(ordinal, name, query)| {
                    let multi = self
                        .select
                        .lower_rule(query, ordinal)
                        .map_err(schemas::map_select_error)?;
                    Ok((name, multi))
                })
                .collect::<Result<Vec<_>, Error>>()?;
            let core_req = schemas::build_compile_request(lowered);
            let pack = self
                .operation
                .compile(core_req)
                .map_err(schemas::map_query_error)?;
            Ok(ProgramHandle {
                operation: Arc::clone(&self.operation),
                instruments: self.instruments.clone(),
                pack,
                rule_ids: checked.rule_ids,
            })
        })
    }
}

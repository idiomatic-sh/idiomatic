//! Project query rows subject to the caller's memory budget.

use super::constants::EMPTY_PIPELINE_RESULT_MESSAGE;
use super::errors::RowsError;
use super::interface::RowsUseCase;
use super::service::{finish_report, plurality_of, prepare_request};
use super::types::{RowsCount, RowsOutcome, RowsPoint, RowsProjection, RunReport, RunRequest};
use crate::application::pipeline::interface::PipelineServicePort;
use crate::application::pipeline::types::Port;
use crate::outbound::corpus::types::ReadFailure;
use crate::outbound::memory::interface::MemoryOutboundPort;
use crate::outbound::memory::types::MemoryBytes;
use crate::outbound::query_headings::interface::QueryHeadingsOutboundPort;
use crate::outbound::query_headings::types::Message;
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_plan::lower::types::RuleId;

/// Execute one table projection with memory checks around the pipeline.
pub(super) struct RowsUseCaseImpl<P, M, H, I> {
    /// Session retaining every row.
    pub(super) pipeline: P,
    /// Memory budget and resident-bytes guard.
    pub(super) memory: M,
    /// Shared dependencies of tabular request preparation and report projection.
    pub(super) projection: RowsProjection<H, I>,
}

impl<P: PipelineServicePort, M: MemoryOutboundPort, H: QueryHeadingsOutboundPort, I: Instruments>
    RowsUseCaseImpl<P, M, H, I>
{
    /// Probes resident memory against `budget`, returning [`RowsError::MemoryBudgetExceeded`] if
    /// over budget or [`RowsError::Io`] on a memory probe failure.
    fn check_memory_within(&self, budget: MemoryBytes, plans: &[RuleId]) -> Result<(), RowsError> {
        let mem_point = PointName::from(RowsPoint::Memory);
        let mem_start = self.projection.instruments.enter(mem_point);
        let probe = self.memory.resident_bytes();
        self.projection.instruments.leave(mem_start, &[]);
        let used = probe.map_err(|err| RowsError::Io {
            what: Port::Memory,
            reason: ReadFailure::from(err.to_string()),
        })?;
        if used > budget {
            return Err(RowsError::MemoryBudgetExceeded {
                used,
                budget,
                plans: plans.to_vec(),
            });
        }
        Ok(())
    }

    /// Executes the full validated `rows` flow and returns the finished table or refusal.
    fn run_rows(&self, request: RunRequest) -> Result<RunReport, RowsError> {
        if request.root.to_str().is_none() {
            return Err(RowsError::PathNotText { path: request.root });
        }

        let plurality = plurality_of(&request.queries);
        let planned = prepare_request(&self.projection, &request, plurality)?;

        let mem_point = PointName::from(RowsPoint::Memory);
        let mem_start = self.projection.instruments.enter(mem_point);
        let budget_res = self.memory.budget();
        self.projection.instruments.leave(mem_start, &[]);
        let budget = budget_res.map_err(|err| RowsError::Io {
            what: Port::Memory,
            reason: ReadFailure::from(err.to_string()),
        })?;

        self.check_memory_within(budget, &planned.rule_ids)?;

        let checked = self
            .pipeline
            .execute_checked(vec![planned.query_request], || {
                self.check_memory_within(budget, &planned.rule_ids)
            });
        let mut answers = checked.results;
        let Some(first) = answers.pop() else {
            return Err(RowsError::Evaluate {
                reason: Message::from(EMPTY_PIPELINE_RESULT_MESSAGE),
            });
        };
        let report = first.map_err(|err| RowsError::from_pipeline(err, plurality))?;
        checked.publish_gate?;

        Ok(finish_report(
            &self.projection,
            &planned.heading_names,
            report,
            request.limit,
            plurality,
        ))
    }
}

impl<P: PipelineServicePort, M: MemoryOutboundPort, H: QueryHeadingsOutboundPort, I: Instruments>
    RowsUseCase for RowsUseCaseImpl<P, M, H, I>
{
    fn rows(&self, request: RunRequest) -> Result<RunReport, RowsError> {
        let point = PointName::from(RowsPoint::Rows);
        let start = self.projection.instruments.enter(point);
        let queries_in = u64::try_from(request.queries.len()).unwrap_or(u64::MAX);
        let result = self.run_rows(request);
        let (outcome, rows_out) = match &result {
            Ok(report) => (
                RowsOutcome::Ok,
                u64::try_from(usize::from(report.total)).unwrap_or(u64::MAX),
            ),
            Err(_) => (RowsOutcome::Refused, 0_u64),
        };
        self.projection
            .instruments
            .outcome(point, OutcomeName::from(outcome));
        let counts = [
            MeasurementCount {
                name: CountName::from(RowsCount::QueriesIn),
                value: CountAmount::from(queries_in),
            },
            MeasurementCount {
                name: CountName::from(RowsCount::RowsOut),
                value: CountAmount::from(rows_out),
            },
        ];
        self.projection.instruments.leave(start, &counts);
        result
    }
}

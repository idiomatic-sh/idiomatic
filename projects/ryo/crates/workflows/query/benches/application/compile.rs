//! Replay workload exercising `CompileService` through the workflow composition root.

use crate::inbound::use_cases::query::{PreparedQuery, QueryReplay};
use instrumentation::Instruments;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    CompilePackRequest, RuleName, RuleSourceEntry, RuleSourceText,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Replay case exercising `CompileService` pack compilation.
pub(crate) struct CompileReplay;

impl<I: Instruments, W: QueryUseCase + 'static> ReplayCase<I, W> for CompileReplay {
    const OPERATION: OperationId = OperationId::new("query.compile");
    type Prepared = PreparedQuery<W>;
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(
        capture: &Capture,
        kit: W,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        <QueryReplay as ReplayCase<I, W>>::prepare(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        match state.worker.compile(CompilePackRequest::FromSources {
            rules: vec![RuleSourceEntry {
                name: RuleName(Box::from("r0")),
                source: RuleSourceText(Box::from("match x: item; emit x;")),
            }],
            settings: Vec::new(),
        }) {
            Ok(pack) => pack.domain.rule_count.0,
            Err(_) => 0_usize,
        }
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "findings",
            if actual == *expected {
                Ok(())
            } else {
                Err(ReplayError::new(format!(
                    "expected {expected}, got {actual}"
                )))
            },
        );
    }
}

//! Replay the `judge` outbound port (`judge`) across all four corpora.

use crate::inbound::use_cases::validate::{
    BenchLowerEnv, RuleAnswers, check_service, expected_lines, load_inputs, lower_service,
    matches_rows,
};
use instrumentation::Instruments;
use ryo_plan::{LowerService, lower::errors::PlanError, lower::types::JudgedQuery};
use ryo_relations::description::types::KindVocabularies;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::{Check as _, CheckedQuery};
use ryo_validate::factory::ValidationFactory as _;
use ryo_validate::outbound::judge::interface::JudgeOutboundPort as _;
use std::marker::PhantomData;

/// Replay case measuring `JudgeOutboundPort::judge` via `factory::plan`.
pub(crate) struct JudgeReplay<I, const SINGLE: bool = false>(PhantomData<I>);

/// Prepared state for [`JudgeReplay`], keeping the lower service concrete for static dispatch.
pub(crate) struct JudgeInput<I: Instruments> {
    /// Underlying lowering service wrapped by `factory::plan` in `run`.
    service: Option<LowerService<BenchLowerEnv>>,
    /// Active recording kit.
    kit: I,
    /// Front-checked queries prepared outside timing.
    checked: Vec<CheckedQuery>,
    /// Corpus syntax kind vocabulary.
    kinds: KindVocabularies,
}

impl<I: Instruments + 'static, const SINGLE: bool> ReplayCase<I> for JudgeReplay<I, SINGLE> {
    const OPERATION: OperationId = OperationId::new(if SINGLE {
        "validate.judge.plan"
    } else {
        "validate.judge"
    });
    type Prepared = JudgeInput<I>;
    type Expected = RuleAnswers;
    type Output<'a>
        = Vec<Result<JudgedQuery, PlanError>>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut inputs = load_inputs(capture)?;
        let mut rows = expected_lines(capture, "JUDGE\t")?;
        if inputs.check_requests.len() != inputs.rule_ids.len()
            || rows.len() != inputs.rule_ids.len()
        {
            return Err(ReplayError::new("judge reference must cover every query"));
        }
        if SINGLE {
            inputs.check_requests.truncate(1);
            inputs.rule_ids.truncate(1);
            rows.truncate(1);
        }
        let front = check_service();
        let checked = inputs
            .check_requests
            .into_iter()
            .map(|request| {
                front
                    .check(request)
                    .map_err(|error| ReplayError::new(error.to_string()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if u64::try_from(checked.len()).ok() != Some(capture.operation_count(Self::OPERATION)?) {
            return Err(ReplayError::new("judge query count differs from capture"));
        }
        Ok(Preparation {
            prepared: JudgeInput {
                service: Some(lower_service()),
                kit,
                checked,
                kinds: inputs.kinds,
            },
            expected: RuleAnswers {
                rows,
                rule_ids: inputs.rule_ids,
            },
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let Some(service) = state.service.take() else {
            return Vec::new();
        };
        let adapter = ryo_validate::factory::new((service, state.kit.clone())).judge();
        state
            .checked
            .iter()
            .map(|query| adapter.judge(query, &state.kinds))
            .collect()
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        if actual.len() != expected.rule_ids.len() {
            checks.check(
                "judge-steps-and-headings",
                Err(ReplayError::new("wrong number of judge results")),
            );
            return;
        }
        let mut found = Vec::with_capacity(actual.len());
        for (rule_id, verdict) in expected.rule_ids.iter().zip(actual) {
            match verdict {
                Ok(judged) => {
                    let headings = judged
                        .headings
                        .iter()
                        .map(AsRef::as_ref)
                        .collect::<Vec<_>>()
                        .join(",");
                    found.push(format!(
                        "JUDGE\t{rule_id}\tsteps={}\theadings={headings}",
                        u64::from(judged.steps),
                    ));
                }
                Err(error) => found.push(format!("JUDGE\t{rule_id}\trefused={error}")),
            }
        }
        matches_rows(checks, "judge-steps-and-headings", &expected.rows, &found);
    }
}

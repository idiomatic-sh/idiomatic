//! Replay the `judge` outbound port (`judge`) across all four corpora.

use crate::inbound::use_cases::validate::{
    check_service, expected_lines, load_inputs, lower_service, matches_rows,
};
use instrumentation::Instruments;
use ryo_plan::{JudgedQuery, PlanError};
use ryo_relations::KindVocabularies;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::{Check as _, CheckedQuery};
use ryo_validate::outbound::judge::factory::plan as judge_adapter;
use ryo_validate::outbound::judge::interface::JudgePort;
use std::marker::PhantomData;

/// Replay case measuring `JudgePort::judge` via `factory::plan`.
pub(crate) struct JudgeReplay<I>(PhantomData<I>);

/// Prepared state for [`JudgeReplay`].
pub(crate) struct JudgeInput<I: Instruments> {
    /// Metered judge adapter bound to the active recording kit.
    adapter: Box<dyn JudgePort>,
    /// Front-checked queries prepared outside timing.
    checked: Vec<CheckedQuery>,
    /// Corpus syntax kind vocabulary.
    kinds: KindVocabularies,
    /// Marker retaining `I`.
    _kit: PhantomData<I>,
}

/// Expected oracle rows for [`JudgeReplay`].
pub(crate) struct JudgeExpected {
    /// Expected `JUDGE` rows.
    rows: Vec<String>,
    /// Rule identifiers matching `checked`.
    rule_ids: Vec<String>,
}

impl<I: Instruments + 'static> ReplayCase<I> for JudgeReplay<I> {
    const OPERATION: OperationId = OperationId::new("validate.judge");
    type Prepared = JudgeInput<I>;
    type Expected = JudgeExpected;
    type Output<'a>
        = Vec<Result<JudgedQuery, PlanError>>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = load_inputs(capture)?;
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
        let rows = expected_lines(capture, "JUDGE\t")?;
        Ok(Preparation {
            prepared: JudgeInput {
                adapter: Box::new(judge_adapter(lower_service(), kit)),
                checked,
                kinds: inputs.kinds,
                _kit: PhantomData,
            },
            expected: JudgeExpected {
                rows,
                rule_ids: inputs.rule_ids,
            },
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state
            .checked
            .iter()
            .map(|query| state.adapter.judge(query, &state.kinds))
            .collect()
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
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

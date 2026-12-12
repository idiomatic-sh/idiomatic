//! Replay the `check` outbound port (`check`, `summary`, `locate`) across all four corpora.

use crate::inbound::use_cases::validate::{
    BenchCheckEnv, check_service, expected_lines, load_inputs, matches_rows,
};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::{Attribution, CheckError, CheckService, QueryRequest, QuerySummary, QueryView};
use ryo_validate::outbound::check::factory::ryoql as check_adapter;
use ryo_validate::outbound::check::interface::CheckPort as _;
use std::marker::PhantomData;

/// Replay case measuring `CheckPort::check`, `summary`, and `locate` via `factory::ryoql`.
pub(crate) struct CheckReplay<I, const SINGLE: bool = false>(PhantomData<I>);

/// Prepared state for [`CheckReplay`], keeping the check service concrete for static dispatch.
pub(crate) struct CheckInput<I: Instruments> {
    /// Underlying front-check service wrapped by `factory::ryoql` in `run`.
    service: Option<CheckService<BenchCheckEnv>>,
    /// Active recording kit.
    kit: I,
    /// Front-check requests moved without cloning during the timed run.
    requests: Vec<QueryRequest>,
    /// First declared syntax kind word to locate in each checked query.
    probe_word: String,
}

/// Expected oracle rows for [`CheckReplay`].
pub(crate) struct CheckExpected {
    /// Expected `CHECK` rows.
    rows: Vec<String>,
    /// Rule identifiers matching `requests`.
    rule_ids: Vec<String>,
}

/// Per-rule output of checking, summarizing, and locating.
pub(crate) struct CheckOutcome {
    /// Summary collected after check succeeds.
    summary: QuerySummary,
    /// Attribution returned by `locate`.
    attribution: Attribution,
}

impl<I: Instruments + 'static, const SINGLE: bool> ReplayCase<I> for CheckReplay<I, SINGLE> {
    const OPERATION: OperationId = OperationId::new(if SINGLE {
        "validate.check.ryoql"
    } else {
        "validate.check"
    });
    type Prepared = CheckInput<I>;
    type Expected = CheckExpected;
    type Output<'a>
        = Vec<Result<CheckOutcome, CheckError>>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut inputs = load_inputs(capture)?;
        let mut rows = expected_lines(capture, "CHECK\t")?;
        if inputs.check_requests.len() != inputs.rule_ids.len()
            || rows.len() != inputs.rule_ids.len()
        {
            return Err(ReplayError::new("check reference must cover every query"));
        }
        if SINGLE {
            inputs.check_requests.truncate(1);
            inputs.rule_ids.truncate(1);
            rows.truncate(1);
        }
        if u64::try_from(inputs.check_requests.len()).ok()
            != Some(capture.operation_count(Self::OPERATION)?)
        {
            return Err(ReplayError::new("check query count differs from capture"));
        }
        let probe_word = inputs
            .kinds
            .0
            .first()
            .and_then(|vocab| vocab.kinds.first())
            .map_or_else(
                || String::from("missing_kind"),
                |word| word.as_ref().to_owned(),
            );
        Ok(Preparation {
            prepared: CheckInput {
                service: Some(check_service()),
                kit,
                requests: inputs.check_requests,
                probe_word,
            },
            expected: CheckExpected {
                rows,
                rule_ids: inputs.rule_ids,
            },
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let Some(service) = state.service.take() else {
            return Vec::new();
        };
        let adapter = check_adapter(service, state.kit.clone());
        std::mem::take(&mut state.requests)
            .into_iter()
            .map(|request| {
                let checked = adapter.check(request)?;
                let summary = adapter.summary(&checked);
                let attribution =
                    adapter.locate(&checked, QueryView::from(state.probe_word.as_str()));
                Ok(CheckOutcome {
                    summary,
                    attribution,
                })
            })
            .collect()
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        if actual.len() != expected.rule_ids.len() {
            checks.check(
                "check-summary-and-locate",
                Err(ReplayError::new("wrong number of check results")),
            );
            return;
        }
        let mut found = Vec::with_capacity(actual.len());
        for (rule_id, verdict) in expected.rule_ids.iter().zip(actual) {
            match verdict {
                Ok(outcome) => {
                    let relations = outcome
                        .summary
                        .relations
                        .iter()
                        .map(AsRef::as_ref)
                        .collect::<Vec<_>>()
                        .join(",");
                    let operators = outcome
                        .summary
                        .operators
                        .iter()
                        .map(|op| format!("{op:?}"))
                        .collect::<Vec<_>>()
                        .join(",");
                    let located = match outcome.attribution {
                        Attribution::Located(_) => "located",
                        Attribution::Unlocated => "unlocated",
                    };
                    found.push(format!(
                        "CHECK\t{rule_id}\trelations={relations}\toperators={operators}\tlocated={located}",
                    ));
                }
                Err(error) => found.push(format!("CHECK\t{rule_id}\trefused={error}")),
            }
        }
        matches_rows(checks, "check-summary-and-locate", &expected.rows, &found);
    }
}
